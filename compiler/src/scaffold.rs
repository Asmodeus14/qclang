//! `qclang new`: the files of a new project.
//!
//! They come from this file alone. Nothing is downloaded, and no other program is started.

use crate::project::{is_name, FILE, NAME_RULE};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

/// It passes `qclang build` as it is, and shows what a promise looks like.
const PROGRAM: &str = "\
// Two qubits that always give the same result when they are measured.

// The line with `given` is a promise. `qclang build` checks it, and fails if the
// gates below do something else.
fn bell(inout a: qubit, inout b: qubit)
    given 00 expect |00> + |11>
{
    H(a);
    CNOT(a, b);
}

fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    bell(a, b);

    cbit first = measure(a);
    cbit second = measure(b);
    return 0;
}
";

/// Why there is no new project: the message and the hint.
pub type Refused = (String, String);

const NEW: &str = "name a new folder";

/// Make a project in `folder`, which has to be new or empty. Nothing is ever replaced.
pub fn create(folder: &Path, name: &str) -> Result<(), Refused> {
    check_name(name)?;
    check_folder(folder)?;

    let manifest =
        format!("[project]\nname = \"{name}\"\nversion = \"0.1.0\"\nmain = \"src/main.qc\"\n");
    let failed = |path: &Path, error, hint: &str| {
        let message = format!("cannot create `{}`: {error}", path.display());
        (message, hint.to_string())
    };
    fs::create_dir_all(folder).map_err(|error| failed(folder, error, NEW))?;
    let half = "the project is not complete. Remove what is there before you try again";
    let sources = folder.join("src");
    fs::create_dir(&sources).map_err(|error| failed(&sources, error, half))?;
    // With `qclang.toml` at the end, half a project is none.
    for (path, text) in [
        (folder.join(".gitignore"), "/target/\n"),
        (sources.join("main.qc"), PROGRAM),
        (folder.join(FILE), &manifest),
    ] {
        let file = File::options().write(true).create_new(true).open(&path);
        file.and_then(|mut file| file.write_all(text.as_bytes()))
            .map_err(|error| failed(&path, error, half))?;
    }
    Ok(())
}

/// The rules of `qclang.toml`, and one more.
fn check_name(name: &str) -> Result<(), Refused> {
    let hint = if !is_name(name) {
        let (first, rest) = NAME_RULE.split_at(1);
        format!(
            "{}{rest}. `--name` sets another name than that of the folder",
            first.to_lowercase()
        )
    } else if name == "std" {
        "this is the library of the compiler. Choose another name".to_string()
    } else if is_device(name) {
        "Windows uses this name for a device. Choose another one".to_string()
    } else {
        return Ok(());
    };
    Err((format!("a project cannot be called `{name}`"), hint))
}

/// Names that Windows keeps for devices. In many versions, `target/nul.qasm` is no normal file
/// either.
fn is_device(name: &str) -> bool {
    let name = name.to_lowercase();
    let number = name.strip_prefix("com").or(name.strip_prefix("lpt"));
    let number = number.is_some_and(|n| n.len() == 1 && ("1"..="9").contains(&n));
    number || ["con", "prn", "aux", "nul"].contains(&name.as_str())
}

fn check_folder(folder: &Path) -> Result<(), Refused> {
    let wrong = |reason: &str, hint: &str| {
        let message = format!("cannot make a project in `{}`: {reason}", folder.display());
        Err((message, hint.to_string()))
    };
    // `metadata` follows links, and finds nothing at the end of a broken one.
    match (fs::metadata(folder), fs::symlink_metadata(folder)) {
        (Ok(kind), _) if !kind.is_dir() => wrong("it is a file", NEW),
        (Err(_), Ok(_)) => wrong("it is a link that leads nowhere", NEW),
        (Err(_), Err(_)) => Ok(()),
        (Ok(_), _) => match fs::read_dir(folder).map(|mut files| files.next().is_none()) {
            Ok(true) => Ok(()),
            Ok(false) => wrong(
                "the folder is not empty",
                "name a new folder. If this one has programs, write a `qclang.toml` for them",
            ),
            Err(error) => wrong(&error.to_string(), NEW),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_devices() {
        for name in ["nul", "CON", "Prn", "aux", "com1", "COM9", "lpt1"] {
            assert!(is_device(name), "{name}");
        }
        for name in [
            "null", "con1", "com", "com0", "com10", "lpt", "bell", "a-con",
        ] {
            assert!(!is_device(name), "{name}");
        }
    }
}
