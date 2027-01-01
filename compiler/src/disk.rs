//! The files of a program on a disk, for [`crate::modules`].

use crate::diagnostic::closest;
use crate::modules::{Files, Missing, Start};
use crate::project::{Problem, Project};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf, Prefix};
use std::rc::Rc;

/// The root folder of a program. Nothing outside it can be imported.
///
/// It is the folder of the `qclang.toml` that the program belongs to. Without one, it is the folder
/// of the program itself.
pub struct Folder {
    /// Without links, `.` and `..`. A program that comes through a pipe can have no real folder,
    /// which only matters if it imports a file.
    root: io::Result<PathBuf>,
    project: Option<Project>,
    /// What messages show in front of a path from the root, such as `app/`.
    shown: String,
    /// Whether the program was named with `\` between folders.
    backslash: bool,
    /// The program's path from the root.
    path: String,
    /// The same without links. For a link to a file outside the root, it is `path`.
    real_path: String,
    /// The names in each folder that was looked at, in order. A folder with thousands of files is
    /// then read once and not for each import.
    lists: RefCell<HashMap<PathBuf, Rc<Vec<String>>>>,
}

impl Folder {
    /// The root folder of `program`. An error if its `qclang.toml` cannot be used.
    pub fn of(program: &Path) -> Result<Self, Problem> {
        let name = program.file_name().unwrap_or_default();
        let name = name.to_string_lossy().into_owned();
        let parent = match program.parent() {
            Some(parent) if parent != Path::new("") => parent,
            _ => Path::new("."),
        };
        let text = program.to_string_lossy();
        let end = text.rfind(|c| c == '/' || (cfg!(windows) && c == '\\'));
        let mut folder = Self {
            root: fs::canonicalize(parent),
            project: None,
            shown: end.map_or(String::new(), |end| text[..=end].to_string()),
            backslash: cfg!(windows) && text.contains('\\'),
            path: name.clone(),
            real_path: String::new(),
            lists: RefCell::default(),
        };
        if let Ok(own) = &folder.root {
            folder.project = Project::around(own)?;
        }
        if let (Ok(own), Some(project)) = (&folder.root, &folder.project) {
            // The folders between the project and the program.
            let own = plain(own);
            let inside = own.strip_prefix(plain(&project.folder)).unwrap_or(&own);
            let inside: Vec<_> = inside.iter().map(|part| part.to_string_lossy()).collect();
            if !inside.is_empty() {
                folder.path = format!("{}/{name}", inside.join("/"));
                folder.shown = shown(parent, &inside, &project.folder, folder.backslash);
                folder.root = Ok(project.folder.clone());
            }
        }
        let real_path = match (&folder.root, fs::canonicalize(program)) {
            (Ok(root), Ok(program)) => below(root, &program),
            _ => None,
        };
        folder.real_path = real_path.unwrap_or_else(|| folder.path.clone());
        Ok(folder)
    }

    /// The folder of a project, for finding its files without a program.
    pub(crate) fn of_project(project: &Project) -> Self {
        Self {
            root: Ok(project.folder.clone()),
            project: Some(project.clone()),
            shown: String::new(),
            backslash: false,
            path: String::new(),
            real_path: String::new(),
            lists: RefCell::default(),
        }
    }

    /// The program, for [`crate::Compiler::build_files`]. `shown` is its path in messages.
    pub fn start<'a>(&'a self, shown: &'a str, text: &'a str) -> Start<'a> {
        Start {
            name: shown,
            path: &self.path,
            real_path: &self.real_path,
            text,
        }
    }

    fn root(&self) -> Result<&Path, Missing> {
        let root = self.root.as_deref();
        root.map_err(|error| Missing::Unreadable(error.to_string()))
    }

    /// The names in a folder. A file in the place of a folder has none.
    fn list(&self, folder: &Path) -> Result<Rc<Vec<String>>, Missing> {
        if let Some(names) = self.lists.borrow().get(folder) {
            return Ok(names.clone());
        }
        if !folder.is_dir() {
            return Err(Missing::NotFound { similar: None });
        }
        let entries = fs::read_dir(folder).map_err(unreadable)?;
        let mut names: Vec<String> = entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .collect();
        names.sort();
        let names = Rc::new(names);
        let mut lists = self.lists.borrow_mut();
        lists.insert(folder.to_path_buf(), names.clone());
        Ok(names)
    }
}

impl Files for Folder {
    /// Each part of the path is looked up in the list of its folder. The system itself would accept
    /// more than the name in the list, such as other upper and lower case letters on Windows.
    fn find(&self, path: &str) -> Result<String, Missing> {
        let root = self.root()?;
        let mut place = root.to_path_buf();
        let mut right: Vec<String> = Vec::new();
        let mut parts = path.split('/');
        while let Some(part) = parts.next() {
            let names = self.list(&place)?;
            let same = |name: &&String| name.to_lowercase() == part.to_lowercase();
            let exact = names.binary_search_by(|name| name.as_str().cmp(part));
            let exact = exact.ok().map(|i| &names[i]);
            let Some(name) = exact.or_else(|| names.iter().find(same)) else {
                let folder = parts.clone().next().is_some();
                let names = names.iter().filter(|name| folder || name.ends_with(".qc"));
                let similar = closest(part, names.map(String::as_str));
                let similar = similar.map(|name| {
                    let rest = parts.map(String::from);
                    let all = right.into_iter().chain([name.to_string()]).chain(rest);
                    all.collect::<Vec<_>>().join("/")
                });
                let exists = |path: &String| root.join(path).is_file();
                return Err(Missing::NotFound {
                    similar: similar.filter(exists),
                });
            };
            // Before the folder is opened, so that a link leads nowhere else.
            place = fs::canonicalize(place.join(name)).map_err(unreadable)?;
            if !plain(&place).starts_with(plain(root)) {
                return Err(Missing::Outside);
            }
            right.push(name.clone());
        }
        let right = right.join("/");
        if right != path {
            return Err(Missing::Spelled(right));
        }
        let kind = fs::metadata(&place).map_err(unreadable)?;
        if kind.is_dir() {
            return Err(Missing::Folder);
        }
        if !kind.is_file() {
            return Err(Missing::Unreadable("it is not a normal file".to_string()));
        }
        let no_text = || Missing::Unreadable("its real path is not Unicode".to_string());
        below(root, &place).ok_or_else(no_text)
    }

    fn read(&self, path: &str) -> Result<String, Missing> {
        let bytes = fs::read(self.root()?.join(path)).map_err(unreadable)?;
        String::from_utf8(bytes).map_err(|_| Missing::NotText)
    }

    fn show(&self, path: &str) -> String {
        // In the same style as the path of the program.
        match self.backslash {
            true => format!("{}{}", self.shown, path.replace('/', "\\")),
            false => format!("{}{path}", self.shown),
        }
    }

    fn project(&self) -> Option<&str> {
        let project = self.project.as_ref();
        project.map(|project| project.file.as_str())
    }
}

/// How a command that runs in the folder `here` writes the path of a file in the project around it,
/// such as `../src/main.qc`. `here` comes from [`fs::canonicalize`].
pub fn from_here(here: &Path, project: &Project, path: &str) -> PathBuf {
    let (here, root) = (plain(here), &project.folder);
    let inside = here.strip_prefix(plain(root)).unwrap_or(Path::new(""));
    let inside: Vec<_> = inside.iter().map(|part| part.to_string_lossy()).collect();
    let start = shown(Path::new(""), &inside, root, cfg!(windows));
    PathBuf::from(start + &path.replace('/', std::path::MAIN_SEPARATOR_STR))
}

/// What messages show in front of a path from `root`, in the style of the folder `typed` in which
/// the program was named. `inside` has the names of the folders from the root to the program. For
/// `app/main.qc` in the folder `app` of a project, that is nothing, and for `main.qc` it is `../`.
fn shown(typed: &Path, inside: &[impl AsRef<str>], root: &Path, backslash: bool) -> String {
    let mut way = typed.to_path_buf();
    for name in inside.iter().rev() {
        match way.components().next_back() {
            Some(Component::Normal(last)) if last == name.as_ref() => {
                way.pop();
            }
            Some(Component::ParentDir) => way.push(".."),
            None | Some(Component::CurDir) => way = PathBuf::from(".."),
            _ => break,
        }
    }
    let here = match way == Path::new("") {
        true => Path::new("."),
        false => &way,
    };
    // A link in the typed path can lead to another folder.
    if !fs::canonicalize(here).is_ok_and(|here| plain(&here) == plain(root)) {
        way = plain(root);
    }
    let mut shown = way.display().to_string();
    if cfg!(windows) && !backslash {
        shown = shown.replace('\\', "/");
    }
    if !shown.is_empty() && !shown.ends_with(std::path::is_separator) {
        shown.push(if backslash { '\\' } else { '/' });
    }
    shown
}

fn unreadable(error: io::Error) -> Missing {
    match error.kind() {
        ErrorKind::NotFound => Missing::NotFound { similar: None },
        _ => Missing::Unreadable(error.to_string()),
    }
}

/// The path from `root` to `file` with `/` between its parts, or `None` if `file` is outside. Both
/// come from [`fs::canonicalize`], so they have no links and are spelled as on the disk.
pub(crate) fn below(root: &Path, file: &Path) -> Option<String> {
    let (root, file) = (plain(root), plain(file));
    let mut parts = Vec::new();
    for part in file.strip_prefix(&root).ok()?.components() {
        match part {
            Component::Normal(name) => parts.push(name.to_str()?.to_string()),
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// A path as people write it. Windows answers with `\\?\C:\work` or `\\?\UNC\server\work`, and
/// these are not equal to `C:\work` and `\\server\work`. Only for comparing: opening a very long
/// path needs the first form.
pub(crate) fn plain(path: &Path) -> PathBuf {
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return path.to_path_buf();
    };
    let start = match prefix.kind() {
        Prefix::VerbatimDisk(drive) => format!("{}:\\", char::from(drive).to_ascii_uppercase()),
        Prefix::Disk(drive) => format!("{}:\\", char::from(drive).to_ascii_uppercase()),
        Prefix::VerbatimUNC(server, share) | Prefix::UNC(server, share) => format!(
            "\\\\{}\\{}\\",
            server.to_string_lossy(),
            share.to_string_lossy()
        ),
        _ => return path.to_path_buf(),
    };
    let mut plain = PathBuf::from(start);
    plain.extend(parts.filter(|part| *part != Component::RootDir));
    plain
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_path_has_one_form_whatever_windows_answers() {
        for (path, expected) in [
            (r"\\?\C:\work\a.qc", r"C:\work\a.qc"),
            (r"c:\work\a.qc", r"C:\work\a.qc"),
            (r"\\?\UNC\server\share\a.qc", r"\\server\share\a.qc"),
            (r"\\server\share\a.qc", r"\\server\share\a.qc"),
            (r"work\a.qc", r"work\a.qc"),
        ] {
            assert_eq!(plain(Path::new(path)), Path::new(expected), "{path}");
        }
    }

    #[test]
    fn a_file_is_below_its_folder_in_every_form() {
        let below = |root: &str, file: &str| below(Path::new(root), Path::new(file));
        let inside = Some("lib/a.qc".to_string());
        assert_eq!(below(r"\\?\C:\app", r"\\?\C:\app\lib\a.qc"), inside);
        assert_eq!(below(r"C:\app", r"\\?\C:\app\lib\a.qc"), inside);
        assert_eq!(below(r"\\?\C:\app", r"c:\app\lib\a.qc"), inside);
        let unc = r"\\?\UNC\server\share\lib\a.qc";
        assert_eq!(below(r"\\server\share", unc), inside);
        for file in [r"C:\app2\a.qc", r"D:\app\a.qc", r"C:\a.qc", r"C:\app"] {
            assert_eq!(below(r"\\?\C:\app", file), None, "{file}");
        }
    }
}
