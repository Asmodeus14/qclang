//! What `qclang update` does, apart from talking to the user.
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// Why an update is not possible, and what helps.
#[derive(Debug)]
pub struct Failure {
    pub reason: String,
    pub hints: Vec<String>,
}

impl Failure {
    fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            hints: Vec::new(),
        }
    }

    fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hints.push(hint.into());
        self
    }
}

impl From<String> for Failure {
    fn from(reason: String) -> Self {
        Self::new(reason)
    }
}

impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Self {
        Self::new(e.to_string())
    }
}

impl From<self_update::errors::Error> for Failure {
    fn from(e: self_update::errors::Error) -> Self {
        Self::new(e.to_string())
    }
}

/// Stop if `program` belongs to a Python package: pip would not know about the new version, and
/// the program for GitHub needs a newer Linux than the one for pip.
pub fn check_not_from_pip(program: &Path) -> Result<(), Failure> {
    if python_package(program).is_none() {
        return Ok(());
    }
    Err(Failure::new(format!(
        "pip installed `{}`, and has to update it too",
        program.display()
    ))
    .hint("run `pip install --upgrade qclang`, or the same with the tool that you used, such as pipx or uv")
    .hint("if an older `qclang update` has replaced this program, repair it with `pip install --force-reinstall --no-deps qclang`"))
}

/// The metadata of the Python package that `program` belongs to, such as `qclang-0.4.0.dist-info`.
///
/// It has a list of all installed files, `RECORD`. Only that decides: a program that somebody
/// copied into the same folder does not belong to the package.
fn python_package(program: &Path) -> Option<PathBuf> {
    // A link, for example from pipx, leads to the installed file.
    let program = program.canonicalize().ok()?;
    let root = program.parent()?.parent()?;
    package_folders(root)
        .iter()
        .flat_map(|folder| entries(folder))
        .filter(|path| {
            let name = file_name(path);
            name.starts_with("qclang-") && name.ends_with(".dist-info")
        })
        .find(|metadata| lists(metadata, &program))
}

/// Where the packages can be if the programs are in `root/bin` or `root\Scripts`.
fn package_folders(root: &Path) -> Vec<PathBuf> {
    let mut folders = vec![
        // Python and virtual environments on Windows, `pip install --user` there, and `--target`.
        root.join("Lib").join("site-packages"),
        root.join("site-packages"),
        root.to_path_buf(),
    ];
    // Linux and macOS: `lib/python3.12/site-packages`, and `dist-packages` on Debian.
    for lib in ["lib", "lib64"] {
        for python in entries(&root.join(lib)) {
            if file_name(&python).starts_with("python") {
                folders.push(python.join("site-packages"));
                folders.push(python.join("dist-packages"));
            }
        }
    }
    folders
}

/// What is in a folder; nothing if it does not exist.
fn entries(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten();
    entries.flatten().map(|entry| entry.path()).collect()
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Does the package with this metadata say that it installed `program`?
fn lists(metadata: &Path, program: &Path) -> bool {
    let Ok(record) = fs::read_to_string(metadata.join("RECORD")) else {
        // Some systems leave the list out. Then the package is theirs, and probably the program too.
        return true;
    };
    let folder = metadata.parent().unwrap_or(metadata);
    record.lines().any(|line| {
        // `../../Scripts/qclang.exe,sha256=...,6004736`, relative to the folder of the packages.
        let path = match line.strip_prefix('"') {
            Some(quoted) => quoted.split('"').next(),
            None => line.split(',').next(),
        };
        let Some(path) = path.map(Path::new) else {
            return false;
        };
        if path.file_name() != program.file_name() {
            return false;
        }
        // For `--target`, pip lists `../../bin/qclang`, but puts `bin` next to the metadata.
        let below: PathBuf = path
            .components()
            .filter(|part| !matches!(part, Component::ParentDir))
            .collect();
        [folder.join(path), folder.join(below)]
            .iter()
            .any(|path| path.canonicalize().is_ok_and(|path| path == program))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    /// A folder with a program and the metadata of a package.
    fn installation(program: &str, metadata: &str, record: Option<&str>) -> (TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join(program);
        let metadata = dir.path().join(metadata);
        assert!(program.starts_with(&dir) && metadata.starts_with(&dir));
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        fs::create_dir_all(&metadata).unwrap();
        fs::write(&program, "a program").unwrap();
        if let Some(record) = record {
            fs::write(metadata.join("RECORD"), record).unwrap();
        }
        (dir, program)
    }

    #[test]
    fn a_program_from_pip_is_recognized_in_every_layout() {
        for (layout, program, packages, record) in [
            (
                "virtual environment on Windows, or Python itself",
                "Scripts/qclang.exe",
                "Lib/site-packages",
                "../../Scripts/qclang.exe",
            ),
            (
                "pip install --user on Windows",
                "Python312/Scripts/qclang.exe",
                "Python312/site-packages",
                "../Scripts/qclang.exe",
            ),
            (
                "virtual environment on Linux or macOS, Homebrew, conda",
                "bin/qclang",
                "lib/python3.12/site-packages",
                "../../../bin/qclang",
            ),
            (
                "pip install --user on Linux",
                ".local/bin/qclang",
                ".local/lib/python3.8/site-packages",
                "../../../bin/qclang",
            ),
            (
                "pip install --user on macOS",
                "Library/Python/3.12/bin/qclang",
                "Library/Python/3.12/lib/python/site-packages",
                "../../../bin/qclang",
            ),
            (
                "Debian and Ubuntu, as root",
                "local/bin/qclang",
                "local/lib/python3.12/dist-packages",
                "../../../bin/qclang",
            ),
            (
                "Fedora",
                "bin/qclang",
                "lib64/python3.13/site-packages",
                "../../../bin/qclang",
            ),
            (
                "pip install --target",
                "bin/qclang",
                ".",
                "../../bin/qclang",
            ),
            ("uv pip install --target", "bin/qclang", ".", "bin/qclang"),
        ] {
            let metadata = format!("{packages}/qclang-0.4.0.dist-info");
            let record =
                format!("qclang-0.4.0.dist-info/METADATA,sha256=x,1\n{record},sha256=x,9\n");
            let (_dir, program) = installation(program, &metadata, Some(&record));
            let found = python_package(&program).unwrap_or_else(|| panic!("{layout}"));
            assert_eq!(file_name(&found), "qclang-0.4.0.dist-info");

            let failure = check_not_from_pip(&program).unwrap_err();
            assert!(failure.reason.contains("pip installed"));
            assert!(failure.hints[0].contains("`pip install --upgrade qclang`"));
            assert!(failure.hints[1].contains("--force-reinstall"));
        }
    }

    #[test]
    fn a_program_that_pip_did_not_install_is_not() {
        let metadata = "lib/python3.12/site-packages/qclang-0.4.0.dist-info";
        // Next to a package that has its program elsewhere, or that has none.
        for record in ["../../../other/qclang,sha256=x,9\n", "qclang/x.py,,\n", ""] {
            let (_dir, program) = installation("bin/qclang", metadata, Some(record));
            assert_eq!(python_package(&program), None, "{record:?}");
        }
        // Next to other packages.
        let other = "lib/python3.12/site-packages/qclang_tools-1.0.dist-info";
        let record = "../../../bin/qclang,,\n";
        let (_dir, program) = installation("bin/qclang", other, Some(record));
        assert_eq!(python_package(&program), None);
        // In ordinary folders.
        for program in ["qclang", "bin/qclang", "Scripts/qclang.exe", "a/b/c/qclang"] {
            let (_dir, program) = installation(program, "empty", None);
            assert_eq!(python_package(&program), None);
            assert!(check_not_from_pip(&program).is_ok());
        }
    }

    #[test]
    fn a_package_without_a_list_counts() {
        let metadata = "lib/python3/dist-packages/qclang-0.4.0.dist-info";
        let (_dir, program) = installation("bin/qclang", metadata, None);
        assert!(python_package(&program).is_some());
    }

    #[test]
    fn a_name_in_quotes_is_understood() {
        let metadata = "lib/python3.12/site-packages/qclang-0.4.0.dist-info";
        let record = "\"../../../bin/qclang\",sha256=x,9\n";
        let (_dir, program) = installation("bin/qclang", metadata, Some(record));
        assert!(python_package(&program).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_program_from_pip_counts() {
        let metadata = "venv/lib/python3.12/site-packages/qclang-0.4.0.dist-info";
        let record = "../../../bin/qclang,sha256=x,9\n";
        let (dir, program) = installation("venv/bin/qclang", metadata, Some(record));
        let link = dir.path().join("qclang");
        std::os::unix::fs::symlink(program, &link).unwrap();
        assert!(python_package(&link).is_some());
    }
}
