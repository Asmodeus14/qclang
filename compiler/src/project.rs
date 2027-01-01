//! `qclang.toml`, the file that describes a project.
//!
//! ```toml
//! [project]
//! name = "repetition"
//! version = "0.1.0"
//! main = "src/main.qc"
//! ```
//!
//! A program belongs to the nearest `qclang.toml` in its own folder or in one above it. The folder
//! of that file is then the root folder of its imports, as [`crate::modules`] describes it.
//!
//! The file only describes. It has no commands and no options, so a project from somebody else
//! runs nothing and changes no setting. A key that nothing would use is an error.
//!
//! `qclang build` compiles `main` into an [`Output`]. No other command looks at that file.

use crate::ast::Span;
use crate::diagnostic::{closest, Diagnostic, Phase, SourceFile, Sources};
use crate::disk::{below, plain, Folder};
use crate::modules::{Files, Missing};
use crate::Build;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use toml_span::value::{Table, Value, ValueInner};

pub const FILE: &str = "qclang.toml";

/// Far more than a project needs.
const MAX_BYTES: u64 = 1024 * 1024;

/// The keys of `[project]`, each with an example for messages.
const KEYS: [(&str, &str); 3] = [
    ("name", "repetition"),
    ("version", "0.1.0"),
    ("main", "src/main.qc"),
];

pub(crate) const NAME_RULE: &str =
    "Use letters from a to z, digits, `-` and `_`, and start with a letter";

fn example(key: &str) -> Option<&'static str> {
    KEYS.iter().find(|(name, _)| *name == key).map(|(_, e)| *e)
}

/// Whether the letters of a name are right. `std` is taken all the same.
pub(crate) fn is_name(name: &str) -> bool {
    let right = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    name.starts_with(|c: char| c.is_ascii_alphabetic()) && name.chars().all(right)
}

/// What `qclang.toml` says.
#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    /// The folder of the file, from [`fs::canonicalize`].
    pub folder: PathBuf,
    /// The full path of the file, for messages.
    pub file: String,
    pub name: String,
    pub version: Option<String>,
    /// See [`Project::main`].
    main: Option<(String, Span)>,
    /// The place of `[project]`.
    header: Span,
    /// The text of the file.
    text: String,
}

/// The keys of the file, with the places that errors can point at.
struct Content {
    header: Span,
    name: String,
    version: Option<String>,
    main: Option<(String, Span)>,
}

/// Why `qclang.toml` cannot be used.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    /// The full path of the file.
    pub file: String,
    /// Empty if it could not be read.
    pub text: String,
    /// In the order of the file.
    pub errors: Vec<Diagnostic>,
}

impl Problem {
    /// The answer for each program of the project. `name` and `text` are those of the program.
    pub fn build(self, name: &str, text: &str) -> Build {
        let mut sources = Sources::single(name, text);
        let number = sources.add(SourceFile {
            name: self.file,
            text: self.text,
            imported: None,
            manifest: true,
        });
        let mut errors = self.errors;
        for error in &mut errors {
            let places = error.related.iter_mut().map(|(span, _)| span);
            for span in error.span.iter_mut().chain(places) {
                span.file = number;
            }
        }
        Build {
            sources,
            result: Err(errors),
            warnings: Vec::new(),
            reports: Vec::new(),
        }
    }
}

impl Project {
    /// The project of the programs in a folder, which comes from [`fs::canonicalize`].
    pub fn around(folder: &Path) -> Result<Option<Self>, Problem> {
        for folder in folder.ancestors() {
            match fs::symlink_metadata(folder.join(FILE)) {
                Ok(_) => return Self::read(folder).map(Some),
                Err(error) => match error.kind() {
                    ErrorKind::NotFound => {}
                    // Whether there is a project here cannot be known. Without one, the program
                    // can import less, and never more than the owner of this folder wants.
                    ErrorKind::PermissionDenied => return Ok(None),
                    _ => return Err(unreadable(folder, &error.to_string(), CHECK_ACCESS)),
                },
            }
        }
        Ok(None)
    }

    fn read(folder: &Path) -> Result<Self, Problem> {
        let text = text(folder)?;
        let file = path_of(folder, FILE);
        match parse(&text) {
            Ok(content) => Ok(Self {
                folder: folder.to_path_buf(),
                file,
                name: content.name,
                version: content.version,
                main: content.main,
                header: content.header,
                text,
            }),
            Err(errors) => Err(Problem { file, text, errors }),
        }
    }

    /// The program that `qclang build` compiles: its path from the folder of the project, with `/`
    /// between the parts. An error if it is not there, or belongs to another project.
    pub fn main(&self) -> Result<&str, Problem> {
        let Some((main, place)) = &self.main else {
            let hint = "Write `main = \"src/main.qc\"` below `[project]`";
            return Err(self.problem(&self.header, "The project has no `main`", hint));
        };
        if let Err(missing) = Folder::of_project(self).find(main) {
            let (message, hint) = self.explain(main, missing);
            return Err(self.problem(place, message, hint));
        }
        // All other commands look for the nearest file. One program never has two projects.
        let program = self.folder.join(main);
        let folder = fs::canonicalize(program.parent().unwrap_or(&self.folder));
        let nearest = folder.ok().and_then(|folder| match Self::around(&folder) {
            Ok(project) => project.map(|project| project.file),
            Err(problem) => Some(problem.file),
        });
        if let Some(nearest) = nearest.filter(|file| *file != self.file) {
            let message = format!("`{main}` belongs to another project: `{nearest}`");
            let hint = "Remove that file, or run `qclang build` in its folder";
            return Err(self.problem(place, message, hint));
        }
        Ok(main)
    }

    /// The message and the hint for a `main` that cannot be used.
    fn explain(&self, main: &str, missing: Missing) -> (String, String) {
        let reason = match missing {
            Missing::NotFound { similar } => {
                let hint = match similar {
                    Some(similar) => format!("Did you mean `{similar}`?"),
                    None => "Check the spelling and the folder".to_string(),
                };
                return (
                    format!("Cannot find `{main}`"),
                    format!("The path starts in the folder of `{FILE}`. {hint}"),
                );
            }
            Missing::Spelled(right) => {
                return (
                    format!("`{main}` is spelled `{right}` on disk"),
                    "Write it in the same way: on some systems, upper and lower case are different files"
                        .to_string(),
                )
            }
            Missing::Outside => {
                return (
                    format!("`{main}` is a link that leads out of the folder of the project"),
                    format!("Move the file into the folder of `{}`", self.file),
                )
            }
            Missing::Folder => {
                return (
                    format!("`{main}` is a folder, not a file"),
                    "Name one of the files in it".to_string(),
                )
            }
            Missing::Unreadable(reason) => reason,
            Missing::NotText => "it is not UTF-8 text".to_string(),
            Missing::NoFiles(place) => format!("{place} has only one file"),
        };
        (
            format!("Cannot read `{main}`: {reason}"),
            CHECK_ACCESS.to_string(),
        )
    }

    /// A problem at a place in the file.
    fn problem(
        &self,
        place: &Span,
        message: impl Into<String>,
        hint: impl Into<String>,
    ) -> Problem {
        Problem {
            file: self.file.clone(),
            text: self.text.clone(),
            errors: vec![Diagnostic::error(Phase::Project, place, message, hint)],
        }
    }
}

// --------------------------------------------------------- the output of `qclang build`

/// The file that `qclang build` writes: `target/<name>.qasm` in the folder of the project.
///
/// The user does not choose this path, and the project can come from somebody else. So nothing
/// here follows a link, which could lead to any other file of the user.
pub struct Output {
    /// From [`fs::canonicalize`], with `target`.
    folder: PathBuf,
    file: PathBuf,
}

/// Why the output cannot be written: the message and the hint.
pub type Refused = (String, Option<&'static str>);

impl Output {
    pub const FOLDER: &'static str = "target";

    /// Remove the output of an earlier build. If this one fails, no old file looks like its result.
    pub fn clear(project: &Project) -> Result<Self, Refused> {
        let folder = project.folder.join(Self::FOLDER);
        let output = Self {
            file: folder.join(format!("{}.qasm", project.name)),
            folder,
        };
        if !output.has_folder()? {
            return Ok(output);
        }
        refuse_link(&output.file, ONLY_HERE)?;
        let shown = plain(&output.file);
        let shown = shown.display();
        let removed = match fs::symlink_metadata(&output.file) {
            Ok(kind) if !kind.is_file() => {
                let message = format!("`{shown}` is in the way: it is not a file");
                return Err((message, Some("remove or rename it")));
            }
            Ok(_) => fs::remove_file(&output.file),
            Err(error) => Err(error),
        };
        match removed {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                Err((format!("cannot replace `{shown}`: {error}"), None))
            }
            _ => Ok(output),
        }
    }

    /// Write the file. After an error, no part of it is there.
    pub fn write(&self, text: &str) -> Result<(), Refused> {
        let cannot = |path: &Path, error: io::Error| {
            let path = plain(path);
            (format!("cannot write `{}`: {error}", path.display()), None)
        };
        if !self.has_folder()? {
            fs::create_dir(&self.folder).map_err(|error| cannot(&self.folder, error))?;
        }
        // Fails if there is something again, also a link.
        let file = File::options()
            .write(true)
            .create_new(true)
            .open(&self.file);
        let mut file = file.map_err(|error| cannot(&self.file, error))?;
        file.write_all(text.as_bytes()).map_err(|error| {
            let _ = fs::remove_file(&self.file);
            cannot(&self.file, error)
        })
    }

    /// Whether `target` is there. An error if it is something else than a folder.
    fn has_folder(&self) -> Result<bool, Refused> {
        refuse_link(&self.folder, ONLY_HERE)?;
        let shown = plain(&self.folder);
        let shown = shown.display();
        match fs::symlink_metadata(&self.folder) {
            Ok(kind) if kind.is_dir() => Ok(true),
            Ok(_) => Err((
                format!("`{shown}` is in the way: it is not a folder"),
                Some("remove or rename it"),
            )),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(error) => Err((format!("cannot open `{shown}`: {error}"), None)),
        }
    }
}

const ONLY_HERE: &str = "remove it. `qclang build` only writes into the folder of the project";

/// An error if there is a link at this path, also if it leads to nothing. An output that is
/// written to a link goes to another place. Links further up in the path are fine.
pub fn refuse_link(path: &Path, hint: &'static str) -> Result<(), Refused> {
    // Without a `/` at the end: for `out/`, the system describes what the link `out` leads to.
    let path: PathBuf = path.components().collect();
    // `.` and `..` are folders, however somebody got there. Windows would answer for the whole path.
    if path.file_name().is_none() {
        return Ok(());
    }
    match fs::symlink_metadata(&path) {
        // On Windows, this includes junctions.
        Ok(kind) if kind.is_symlink() => {
            let message = format!("`{}` is a link", plain(&path).display());
            Err((message, Some(hint)))
        }
        _ => Ok(()),
    }
}

// ------------------------------------------------------------------- the file on the disk

const CHECK_ACCESS: &str = "Check whether other programs can open the file";

fn path_of(folder: &Path, name: &str) -> String {
    plain(&folder.join(name)).display().to_string()
}

/// The problem of a file that has no text to point at.
fn whole_file(folder: &Path, message: String, hint: &str) -> Problem {
    let error = Diagnostic {
        span: None,
        ..Diagnostic::error(Phase::Project, &Span::default(), message, hint)
    };
    Problem {
        file: path_of(folder, FILE),
        text: String::new(),
        errors: vec![error],
    }
}

fn unreadable(folder: &Path, reason: &str, hint: &str) -> Problem {
    let file = path_of(folder, FILE);
    whole_file(folder, format!("Cannot read `{file}`: {reason}"), hint)
}

/// The name of the file on the disk, if it is not spelled right. Windows finds `QCLang.toml` too.
fn other_spelling(folder: &Path) -> Option<String> {
    let names = fs::read_dir(folder).ok()?;
    let names = names.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
    let same: Vec<String> = names.filter(|n| n.to_lowercase() == FILE).collect();
    match same.iter().any(|name| name == FILE) {
        true => None,
        false => same.into_iter().next(),
    }
}

fn text(folder: &Path) -> Result<String, Problem> {
    let wrong = |reason: &str, hint: &str| Err(unreadable(folder, reason, hint));
    if let Some(name) = other_spelling(folder) {
        let file = path_of(folder, &name);
        let hint = "Rename it. On Linux, a file with another spelling is not found";
        return Err(whole_file(
            folder,
            format!("`{file}` has to be spelled `{FILE}`"),
            hint,
        ));
    }

    // A link to another place could show a line of any file in an error message. Whether there is
    // a file at the other end is not told either.
    let path = folder.join(FILE);
    let is_link = fs::symlink_metadata(&path).is_ok_and(|kind| kind.is_symlink());
    let real = match fs::canonicalize(&path) {
        Ok(real) if below(folder, &real).is_some() => real,
        Err(error) if !is_link => return wrong(&error.to_string(), CHECK_ACCESS),
        _ => {
            return wrong(
                "it is a link that does not lead to a file in its own folder",
                "Put a normal file in its place",
            )
        }
    };
    let not_a_file = "A project is described by a text file with this name. Rename this one";
    match fs::metadata(&real) {
        Ok(kind) if kind.is_dir() => return wrong("it is a folder", not_a_file),
        Ok(kind) if !kind.is_file() => return wrong("it is not a normal file", not_a_file),
        Ok(_) => {}
        Err(error) => return wrong(&error.to_string(), CHECK_ACCESS),
    }

    let mut bytes = Vec::new();
    let file = File::open(&real);
    // One byte more tells whether the file goes on.
    let read = file.and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes));
    if let Err(error) = read {
        return wrong(&error.to_string(), CHECK_ACCESS);
    }
    if bytes.len() as u64 > MAX_BYTES {
        return wrong(
            "it is larger than 1 MiB",
            "It only describes the project, in a few lines",
        );
    }
    match String::from_utf8(bytes) {
        // Some editors put an invisible mark at the start.
        Ok(text) => Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string()),
        Err(_) => wrong("it is not UTF-8 text", "Save the file as UTF-8"),
    }
}

// ---------------------------------------------------------------------------- its content

fn parse(text: &str) -> Result<Content, Vec<Diagnostic>> {
    let file = toml_span::parse(text).map_err(|error| vec![broken(text, &error)])?;
    let mut check = Check {
        text,
        errors: Vec::new(),
    };
    let found = check.file(&file);
    let mut errors = check.errors;
    match found {
        Some(found) if errors.is_empty() => Ok(found),
        _ => {
            // The parser sorts the keys by name.
            errors.sort_by_key(|error| error.span.as_ref().map(|span| span.start));
            Err(errors)
        }
    }
}

/// The error for a text that is not TOML.
fn broken(text: &str, error: &toml_span::Error) -> Diagnostic {
    use toml_span::ErrorKind::*;
    let twice = |key: &str, first| {
        let message = format!("`{key}` is there twice");
        problem(text, error.span, message, "Remove one of the two").relate(
            &place(text, first),
            "first one",
            "",
        )
    };
    if let Some(better) = without_quotes(text, error) {
        return better;
    }
    let hint = "The file has the line `[project]`, and lines such as `name = \"repetition\"`";
    match &error.kind {
        DuplicateKey { key, first } => twice(key, *first),
        DuplicateTable { name, first } => twice(name, *first),
        // For these, only the start of the place is right.
        Wanted { .. } | Unexpected(_) | UnexpectedEof => {
            let start = error.span.start;
            let one = toml_span::Span::new(start, start.saturating_add(1));
            problem(text, one, sentence(error), hint)
        }
        // As in `main = "src\main.qc"`.
        InvalidEscape(_) | InvalidHexEscape(_) | InvalidEscapeValue(_) => {
            let hint = "Between quotes, `\\` starts a special character. In a path, write `/`";
            problem(text, error.span, sentence(error), hint)
        }
        _ => problem(text, error.span, sentence(error), hint),
    }
}

/// The error for `version = 0.1.0`, which is not even TOML. The parser sees two numbers in it.
fn without_quotes(text: &str, error: &toml_span::Error) -> Option<Diagnostic> {
    let at = place(text, error.span).start;
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let line = text[start..].lines().next()?;
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    let example = example(key)?;
    let written = value.split('#').next()?.trim();
    if written.is_empty() || written.starts_with(['"', '\'']) {
        return None;
    }
    let start = start + line.len() - value.trim_start().len();
    let span = toml_span::Span::new(start, start + written.len());
    let message = format!("`{key}` has to be text in quotes");
    let hint = format!("Write `{key} = \"{example}\"`");
    Some(problem(text, span, message, hint))
}

fn sentence(error: &toml_span::Error) -> String {
    if let toml_span::ErrorKind::UnexpectedEof = error.kind {
        return "The file ends too early".to_string();
    }
    let mut text = error.to_string();
    if let toml_span::ErrorKind::Wanted { found: "eof", .. } = error.kind {
        text = text.replace("found eof", "found the end of the file");
    }
    let mut chars = text.chars();
    let first = chars.next().map(|c| c.to_ascii_uppercase());
    first.into_iter().chain(chars).collect()
}

fn problem(
    text: &str,
    span: toml_span::Span,
    message: impl Into<String>,
    hint: impl Into<String>,
) -> Diagnostic {
    Diagnostic::error(Phase::Project, &place(text, span), message, hint)
}

/// A place in the file. The parser counts bytes, and a place could end inside a character.
fn place(text: &str, span: toml_span::Span) -> Span {
    let mut start = span.start.min(text.len());
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    let before = &text[..start];
    let line = before.rfind('\n').map_or(0, |i| i + 1);
    Span::new(
        before.matches('\n').count() + 1,
        before[line..].chars().count() + 1,
        start,
        span.end.max(start),
    )
}

struct Check<'a> {
    text: &'a str,
    errors: Vec<Diagnostic>,
}

impl Check<'_> {
    fn add(&mut self, span: toml_span::Span, message: impl Into<String>, hint: impl Into<String>) {
        self.errors.push(problem(self.text, span, message, hint));
    }

    fn file(&mut self, file: &Value) -> Option<Content> {
        let tables = file.as_table()?;
        for key in tables.keys() {
            let name = key.name.as_ref();
            if name == "project" || self.is_planned(name, key.span) {
                continue;
            }
            if example(name).is_some() {
                self.add(
                    key.span,
                    format!("`{name}` has to stand below `[project]`"),
                    "Write `[project]` in the line above it",
                );
            } else {
                let hint = match closest(name, ["project"]) {
                    Some(similar) => format!("Did you mean `{similar}`?"),
                    None => "There is only the table `[project]`".to_string(),
                };
                self.add(key.span, format!("Unknown key `{name}`"), hint);
            }
        }
        let Some((key, project)) = tables.get_key_value("project") else {
            // Not in addition to what is wrong above.
            if self.errors.is_empty() {
                let hint = "Write `[project]`, and `name = \"repetition\"` below it";
                self.add(toml_span::Span::new(0, 0), "`[project]` is missing", hint);
            }
            return None;
        };
        let Some(table) = project.as_table() else {
            let message = format!("`project` has to be a table, not {}", kind(project));
            let hint = "Write `[project]` in a line of its own";
            self.add(key.span, message, hint);
            return None;
        };
        self.project(key.span, table)
    }

    fn project(&mut self, header: toml_span::Span, table: &Table) -> Option<Content> {
        let before = self.errors.len();
        for key in table.keys() {
            let name = key.name.as_ref();
            if example(name).is_some() || self.is_planned(name, key.span) {
                continue;
            }
            let keys = KEYS.map(|(key, _)| key);
            let hint = match closest(name, keys) {
                Some(similar) => format!("Did you mean `{similar}`?"),
                None => format!("`[project]` has: {}", keys.join(", ")),
            };
            self.add(key.span, format!("Unknown key `{name}`"), hint);
        }
        let name = self.name(table);
        let version = self.version(table);
        let main = self.main(table);
        if name.is_none() && self.errors.len() == before {
            let hint = "Write `name = \"repetition\"` below `[project]`";
            self.add(header, "The project has no `name`", hint);
        }
        Some(Content {
            header: place(self.text, header),
            name: name?,
            version,
            main,
        })
    }

    /// Whether a later version will use this key. It would do nothing today.
    fn is_planned(&mut self, key: &str, span: toml_span::Span) -> bool {
        let (what, hint) = match key {
            "dependencies" => (
                "`[dependencies]`",
                "Remove it. Programs can import `std` and the files of their own project. It will come with `qclang fetch`",
            ),
            _ => return false,
        };
        self.add(span, format!("{what} is not supported yet"), hint);
        true
    }

    /// The text of a key, if it is there.
    fn string<'v>(&mut self, table: &'v Table, key: &str) -> Option<(&'v str, toml_span::Span)> {
        let value = table.get(key)?;
        let text = value.as_str();
        if text.is_none() {
            self.add(
                value.span,
                format!("`{key}` has to be text in quotes, not {}", kind(value)),
                format!("Write `{key} = \"{}\"`", example(key)?),
            );
        }
        Some((text?, value.span))
    }

    fn name(&mut self, table: &Table) -> Option<String> {
        let (name, span) = self.string(table, "name")?;
        if name.is_empty() {
            self.add(span, "The name of the project is empty", NAME_RULE);
        } else if !is_name(name) {
            self.add(span, "This cannot be the name of a project", NAME_RULE);
        } else if name == "std" {
            self.add(
                span,
                "A project cannot be called `std`, which is the library of the compiler",
                "Give it another name",
            );
        }
        Some(name.to_string())
    }

    fn version(&mut self, table: &Table) -> Option<String> {
        let (version, span) = self.string(table, "version")?;
        let number = |part: &str| {
            let digits = !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
            digits && (part == "0" || !part.starts_with('0'))
        };
        let parts: Vec<&str> = version.split('.').collect();
        if parts.len() != 3 || !parts.into_iter().all(number) {
            self.add(
                span,
                "This is not a version of a project",
                "Write three numbers without zeros in front of them, as in `0.1.0`",
            );
        }
        Some(version.to_string())
    }

    /// The rules are those for imports, but there is no reason for `.` or `..`: the path starts in
    /// the highest folder that it may use.
    fn main(&mut self, table: &Table) -> Option<(String, Span)> {
        let (path, span) = self.string(table, "main")?;
        if let Some((message, hint)) = wrong_path(path) {
            self.add(span, message, hint);
        }
        Some((path.to_string(), place(self.text, span)))
    }
}

/// Why `main` cannot be this path: the message and the hint. Whether there is such a file only
/// matters for `qclang build`.
fn wrong_path(path: &str) -> Option<(String, String)> {
    const EXAMPLE: &str = "Write the path from the folder of `qclang.toml`, as in `src/main.qc`";
    let wrong = |message: String, hint: &str| Some((message, hint.to_string()));
    if path.is_empty() {
        return wrong("The path is empty".into(), EXAMPLE);
    }
    let mut start = path.chars();
    let drive = start.next().is_some_and(|c| c.is_ascii_alphabetic()) && start.next() == Some(':');
    if path.starts_with(['/', '\\']) || drive || path.contains("://") {
        return wrong("`main` cannot be an absolute path".into(), EXAMPLE);
    }
    // `"src\test.qc"` has a tab in it, and no `\`.
    if path.contains(char::is_control) {
        return wrong(
            "There is an invisible character in this path".into(),
            "Between quotes, `\\` starts a special character. In a path, write `/`",
        );
    }
    if path.contains('\\') {
        return Some((
            "Write `/` between folders, not `\\`".into(),
            format!(
                "`main = \"{}\"` works on every system",
                path.replace('\\', "/")
            ),
        ));
    }
    if let Some(c) = path.chars().find(|c| ":<>|?*\"".contains(*c)) {
        return wrong(
            format!("`{c}` cannot be part of a file name on every system"),
            "Rename the file. Letters, digits, `_` and `-` work everywhere",
        );
    }
    let mut parts = path.split('/');
    if let Some(part) = parts.clone().find(|part| matches!(*part, "." | "..")) {
        return wrong(format!("`main` cannot contain `{part}`"), EXAMPLE);
    }
    if parts.any(str::is_empty) {
        return wrong(format!("`{path}` has an empty part"), EXAMPLE);
    }
    match path.strip_suffix(".qc") {
        None => wrong(
            format!("`{path}` does not end in `.qc`"),
            "`main` is the QCLang file with the function `main`",
        ),
        Some(stem) if stem.is_empty() || stem.ends_with('/') => {
            wrong(format!("`{path}` has no name in front of `.qc`"), EXAMPLE)
        }
        Some(_) => None,
    }
}

/// What a value is, after "not".
fn kind(value: &Value) -> &'static str {
    match value.as_ref() {
        ValueInner::String(_) => "text",
        ValueInner::Integer(_) | ValueInner::Float(_) => "a number",
        ValueInner::Boolean(_) => "`true` or `false`",
        ValueInner::Array(_) => "a list",
        ValueInner::Table(_) => "a table",
    }
}
