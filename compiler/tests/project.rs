//! `qclang.toml`: which programs belong to a project, what they can import, and the errors.
use qclang_compiler::disk::Folder;
use qclang_compiler::project::Project;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// `app/main.qc` imports `lib/x.qc` of the same project.
const MAIN: &str = "import \"../lib/x.qc\";
fn main() -> int { qubit q = |0>; x::flip(q); cbit c = measure(q); return 0; }
";
const X: &str = "pub fn flip(inout q: qubit) given 0 expect 1: 100% { X(q); }\n";
/// A program without imports.
const ALONE: &str = "fn main() -> int { qubit q = |0>; X(q); cbit c = measure(q); return 0; }\n";
const PROJECT: &str = "[project]\nname = \"repetition\"\nversion = \"0.1.0\"\n";

/// A fresh folder with these files.
fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("project_{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (path, text) in files {
        write(&dir, path, text);
    }
    dir
}

fn write(dir: &Path, path: &str, text: impl AsRef<[u8]>) {
    let path = dir.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// The exit status, and stdout and stderr together.
fn run(dir: &Path, args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_qclang"))
        .current_dir(dir)
        .args(["--color", "never"])
        .args(args)
        .output()
        .expect("failed to run qclang");
    let text = [o.stdout, o.stderr].map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    (o.status.code().unwrap(), text.concat())
}

fn works(dir: &Path, args: &[&str]) -> String {
    let (status, text) = run(dir, args);
    assert_eq!(status, 0, "{args:?}: {text}");
    text
}

fn fails(dir: &Path, args: &[&str]) -> String {
    let (status, text) = run(dir, args);
    assert_eq!(status, 1, "{args:?}: {text}");
    text
}

/// The full path of a file, as people write it.
fn full(dir: &Path, name: &str) -> String {
    let dir = fs::canonicalize(dir).unwrap().display().to_string();
    let dir = dir.strip_prefix(r"\\?\").unwrap_or(&dir);
    let name = name.replace('/', std::path::MAIN_SEPARATOR_STR);
    format!("{dir}{}{name}", std::path::MAIN_SEPARATOR)
}

/// `false` if this computer does not let programs make links, as Windows without its developer
/// mode. In CI they always work.
fn link(target: &Path, link: &Path) -> bool {
    #[cfg(windows)]
    let made = match target.is_dir() {
        true => std::os::windows::fs::symlink_dir(target, link),
        false => std::os::windows::fs::symlink_file(target, link),
    };
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    if let Err(e) = &made {
        assert!(std::env::var_os("CI").is_none(), "cannot make a link: {e}");
        eprintln!("not tested, because this computer does not let programs make links: {e}");
    }
    made.is_ok()
}

// ------------------------------------------------------------------------ what works

const TWO_FOLDERS: [(&str, &str); 3] = [
    ("qclang.toml", PROJECT),
    ("app/main.qc", MAIN),
    ("lib/x.qc", X),
];

#[test]
fn a_program_can_import_from_the_whole_project() {
    let dir = folder("whole", &TWO_FOLDERS);
    let app = dir.join("app");
    // The folder where the command runs does not matter.
    let path = full(&dir, "app/main.qc");
    for (from, program) in [
        (&dir, "app/main.qc"),
        (&dir, "./app/main.qc"),
        (&app, "main.qc"),
        (&app, "./main.qc"),
        (&app, "../app/main.qc"),
        (&dir.join("lib"), "../app/main.qc"),
        (&std::env::temp_dir(), path.as_str()),
    ] {
        let text = works(from, &["check", program]);
        assert!(text.contains(&format!("Checked {program}\n")), "{text}");
        assert!(text.contains(", 1 promise kept\n"), "{text}");
    }

    works(&dir, &["compile", "app/main.qc"]);
    let qasm = fs::read_to_string(dir.join("app/main.qasm")).unwrap();
    assert!(qasm.ends_with("x q[0];\nc[0] = measure q[0];\n"), "{qasm}");
    let text = works(&app, &["test", "."]);
    assert!(text.contains("pass  main.qc  matches main.qasm"), "{text}");
    let text = works(&app, &["run", "main.qc", "--provider", "local"]);
    assert!(text.contains("gates           1\n"), "{text}");
    // `-o` works as before: the folders below the common one of the programs, not the project.
    works(&dir, &["compile", "app/main.qc", "-o", "out"]);
    assert_eq!(fs::read_to_string(dir.join("out/main.qasm")).unwrap(), qasm);
}

#[test]
fn without_the_file_the_folder_of_the_program_is_the_limit() {
    let dir = folder("without", &TWO_FOLDERS[1..]);
    let expected = "error[import]: `../lib/x.qc` is outside the folder of the program
 --> app/main.qc:1:8
  |
1 | import \"../lib/x.qc\";
  |        ^^^^^^^^^^^^^
  |
  = hint: move the file into the folder of `main.qc`, compile a program in a folder above both, or write a `qclang.toml` in that folder

error: could not compile `app/main.qc` due to 1 error
";
    assert_eq!(fails(&dir, &["check", "app/main.qc"]), expected);
    for args in [
        ["compile", "app/main.qc"],
        ["run", "app/main.qc"],
        ["test", "app"],
    ] {
        let text = fails(&dir, &args);
        assert!(text.contains("outside the folder of the program"), "{text}");
    }
    assert!(!dir.join("app/main.qasm").exists());
    // Nothing else is needed for a program with imports from its own folder.
    write(&dir, "main.qc", MAIN.replace("../lib", "lib"));
    works(&dir, &["check", "main.qc", "lib/x.qc"]);
    // The last way in the hint. The others are to move `x.qc`, or this `main.qc`.
    write(&dir, "qclang.toml", "[project]\nname = \"a\"\n");
    works(&dir, &["check", "app/main.qc"]);
}

#[test]
fn a_project_does_not_change_the_output() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/modules");
    let dir = folder("output", &[("qclang.toml", PROJECT)]);
    let mut todo = vec![PathBuf::new()];
    while let Some(next) = todo.pop() {
        for entry in fs::read_dir(examples.join(&next)).unwrap() {
            let name = next.join(entry.unwrap().file_name());
            match examples.join(&name).is_dir() {
                true => todo.push(name),
                false => {
                    let text = fs::read(examples.join(&name)).unwrap();
                    write(&dir, &format!("a/b/{}", name.display()), text);
                }
            }
        }
    }
    let text = works(&dir, &["test", "a/b"]);
    assert!(text.contains("pass  main.qc"), "{text}");
    assert!(text.contains("  matches main.qasm"), "{text}");
}

#[test]
fn the_nearest_file_counts() {
    let dir = folder("nearest", &TWO_FOLDERS);
    let main = MAIN.replace("../lib", "../../../lib");
    write(&dir, "a/b/c/main.qc", &main);
    works(&dir, &["check", "a/b/c/main.qc"]);

    // Each program has its own project.
    write(&dir, "a/qclang.toml", "[project]\nname = \"a\"\n");
    let text = fails(&dir, &["check", "app/main.qc", "a/b/c/main.qc"]);
    assert!(text.contains("Checked app/main.qc\n"), "{text}");
    let expected = format!(
        "error[import]: `../../../lib/x.qc` is outside the folder of the project
 --> a/b/c/main.qc:1:8
  |
1 | import \"../../../lib/x.qc\";
  |        ^^^^^^^^^^^^^^^^^^^
  |
  = hint: move the file into the folder of `{}`
",
        full(&dir, "a/qclang.toml")
    );
    assert!(text.contains(&expected), "{text}");
    assert!(text.ends_with("error: 1 of 2 files failed\n"), "{text}");

    let project = |program: &str| {
        let folder = fs::canonicalize(dir.join(program)).unwrap();
        Project::around(&folder).unwrap().unwrap()
    };
    assert_eq!(project("a/b/c").name, "a");
    assert_eq!(project("a/b/c").version, None);
    assert_eq!(project("a").file, full(&dir, "a/qclang.toml"));
    assert_eq!(project("app").name, "repetition");
    assert_eq!(project("app").version.as_deref(), Some("0.1.0"));
    assert_eq!(project("").folder, fs::canonicalize(&dir).unwrap());
}

#[test]
fn an_imported_file_belongs_to_the_project_of_the_program() {
    let dir = folder("nested", &TWO_FOLDERS);
    // It imports a file above its own `qclang.toml`, which nobody reads here: it is broken.
    let x = format!(
        "import \"../more/y.qc\";\n{}",
        X.replace("X(q)", "y::go(q)")
    );
    write(&dir, "lib/x.qc", x);
    write(&dir, "more/y.qc", X.replace("flip", "go"));
    write(&dir, "lib/qclang.toml", "SECRET = [");
    let text = works(&dir, &["check", "app/main.qc"]);
    assert!(text.contains(", 2 promises kept\n"), "{text}");
    // For the file itself, it is the nearest one.
    let text = fails(&dir, &["check", "lib/x.qc"]);
    let place = format!(" --> {}:1:", full(&dir, "lib/qclang.toml"));
    assert!(text.contains(&place), "{text}");
    write(&dir, "lib/qclang.toml", PROJECT);
    let text = fails(&dir, &["check", "lib/x.qc"]);
    assert!(text.contains("`../more/y.qc` is outside the folder of the project"));
}

#[test]
fn messages_show_other_files_like_the_program() {
    let dir = folder("shown", &TWO_FOLDERS);
    write(&dir, "lib/x.qc", X.replace("X(q)", "Z(q)"));
    for (from, program, shown) in [
        ("", "app/main.qc", "lib/x.qc".to_string()),
        ("", "./app/main.qc", "./lib/x.qc".to_string()),
        ("app", "main.qc", "../lib/x.qc".to_string()),
        ("app", "./main.qc", "../lib/x.qc".to_string()),
        ("lib", "../app/main.qc", "../lib/x.qc".to_string()),
        ("", &full(&dir, "app/main.qc"), full(&dir, "lib/x.qc")),
        #[cfg(windows)]
        ("", r"app\main.qc", r"lib\x.qc".to_string()),
        #[cfg(windows)]
        ("lib", r"..\app\main.qc", r"..\lib\x.qc".to_string()),
        #[cfg(windows)]
        ("", "APP/main.qc", full(&dir, "lib/x.qc").replace('\\', "/")),
    ] {
        let text = fails(&dir.join(from), &["check", program]);
        let place = format!("\n --> {shown}:1:29\n");
        assert!(text.contains(&place), "{program}: {text}");
        let way = format!(" imported at {program}:1:8\n");
        assert!(text.contains(&way), "{program}: {text}");
    }
    // Paths in the text of an error start at the project.
    write(&dir, "lib/x.qc", "import \"../app/main.qc\";");
    let text = fails(&dir.join("app"), &["check", "main.qc"]);
    let way = "`app/main.qc` imports itself: `app/main.qc` -> `lib/x.qc` -> `app/main.qc`";
    assert!(text.contains(way), "{text}");
}

// ---------------------------------------------------------------------- what stays outside

#[test]
fn nothing_outside_the_project_can_be_imported() {
    let dir = folder(
        "outside",
        &[("secret.qc", "SECRET"), ("p2/secret.qc", "SECRET")],
    );
    let project = dir.join("p");
    for (path, text) in TWO_FOLDERS {
        write(&project, path, text);
    }
    let error = |path: &str| {
        write(
            &project,
            "app/bad.qc",
            format!("import \"{path}\";\n{ALONE}"),
        );
        let text = fails(&project, &["check", "app/bad.qc"]);
        assert!(!text.contains("SECRET"), "{text}");
        text
    };
    let hint = format!(
        "= hint: move the file into the folder of `{}`\n",
        full(&project, "qclang.toml")
    );
    for path in [
        "../../secret.qc",
        "../../missing.qc",
        "../lib/../../secret.qc",
        "../../p/lib/x.qc",
        "../../p2/secret.qc",
    ] {
        let text = error(path);
        let message = format!("error[import]: `{path}` is outside the folder of the project\n");
        assert!(text.starts_with(&message), "{text}");
        assert!(text.contains(&hint), "{text}");
    }
    let absolute = full(&project, "lib/x.qc").replace('\\', "/");
    for path in [&absolute, "/lib/x.qc", "C:/lib/x.qc", "file:///lib/x.qc"] {
        let text = error(path);
        assert!(
            text.starts_with("error[import]: cannot import an absolute path\n"),
            "{text}"
        );
    }

    if !link(&dir.join("secret.qc"), &project.join("lib/out.qc")) {
        return;
    }
    assert!(link(&dir.join("p2"), &project.join("lib/folder")));
    for path in ["../lib/out.qc", "../lib/folder/secret.qc"] {
        let text = error(path);
        let message = format!(
            "error[import]: `{path}` is a link that leads out of the folder of the project\n"
        );
        assert!(text.starts_with(&message), "{text}");
        assert!(text.contains(&hint), "{text}");
    }
    // One that stays inside is fine, and the same file as without the link.
    assert!(link(
        &project.join("lib/x.qc"),
        &project.join("app/near.qc")
    ));
    let main = MAIN.replace("x::flip(q);", "x::flip(q); near::flip(q);");
    write(
        &project,
        "app/two.qc",
        format!("import \"near.qc\";\n{main}"),
    );
    let text = works(&project, &["check", "app/two.qc"]);
    assert!(text.contains(", 1 promise kept\n"), "{text}");
}

#[test]
fn a_program_in_a_linked_folder_belongs_to_the_real_one() {
    let dir = folder("linked_folder", &[]);
    for (path, text) in TWO_FOLDERS {
        write(&dir.join("p"), path, text);
    }
    if !link(&dir.join("p/app"), &dir.join("app")) {
        return;
    }
    works(&dir, &["check", "app/main.qc"]);
    write(&dir, "p/lib/x.qc", X.replace("X(q)", "Z(q)"));
    let text = fails(&dir, &["check", "app/main.qc"]);
    let shown = full(&dir, "p/lib/x.qc");
    let shown = match cfg!(windows) {
        true => shown.replace('\\', "/"),
        false => shown,
    };
    assert!(text.contains(&format!("\n --> {shown}:1:29\n")), "{text}");
    // A program that is itself a link belongs to the folder where the link is.
    write(&dir, "p/lib/x.qc", X);
    write(&dir, "main.qc", MAIN);
    assert!(link(&dir.join("main.qc"), &dir.join("p/app/linked.qc")));
    works(&dir, &["check", "p/app/linked.qc"]);
}

#[test]
fn the_file_itself_can_be_a_link_only_inside_its_folder() {
    let dir = folder("linked_file", &[("secret.txt", "SECRET = [")]);
    let project = dir.join("p");
    write(&project, "main.qc", ALONE);
    write(&project, "config/real.toml", PROJECT);
    let file = project.join("qclang.toml");
    if !link(&dir.join("secret.txt"), &file) {
        return;
    }
    let expected = format!(
        "error[project]: cannot read `{0}`: it is a link that does not lead to a file in its own folder
 = hint: put a normal file in its place

error: could not compile `main.qc` due to 1 error in `{0}`
",
        full(&project, "qclang.toml")
    );
    assert_eq!(fails(&project, &["check", "main.qc"]), expected);
    // Whether a file exists out there is not told.
    fs::remove_file(dir.join("secret.txt")).unwrap();
    assert_eq!(fails(&project, &["check", "main.qc"]), expected);
    fs::remove_file(&file).unwrap();
    assert!(link(&project.join("config/real.toml"), &file));
    works(&project, &["check", "main.qc"]);
}

// ---------------------------------------------------------------------- a file with errors

/// Every program is an error if its `qclang.toml` is, so these have no imports.
fn errors_of(name: &str, text: impl AsRef<[u8]>) -> String {
    let dir = folder(name, &[("app/main.qc", ALONE)]);
    write(&dir, "qclang.toml", text);
    let text = fails(&dir, &["check", "app/main.qc"]);
    text.replace(&full(&dir, "qclang.toml"), "FILE")
}

/// Each message is shown with the right place and hint, in this order, and nothing else is.
fn shows(name: &str, text: &str, errors: &[(&str, &str, &str)]) {
    let shown = errors_of(name, text);
    assert_eq!(shown.matches("error[").count(), errors.len(), "{shown}");
    for ((message, place, hint), found) in errors.iter().zip(shown.split("\n\n")) {
        let start = format!("error[project]: {message}\n --> FILE:{place}\n");
        assert!(found.starts_with(&start), "{text:?}: no {start}in\n{shown}");
        let end = format!("  = hint: {hint}");
        assert!(found.ends_with(&end), "{text:?}: no {end}\nin\n{shown}");
    }
}

#[test]
fn an_error_shows_the_line() {
    let text = "[project]\nname = \"repetition\"\nauthors = [\"me\"]\n";
    assert_eq!(
        errors_of("line", text),
        "error[project]: unknown key `authors`
 --> FILE:3:1
  |
3 | authors = [\"me\"]
  | ^^^^^^^
  |
  = hint: `[project]` has: name, version, main

error: could not compile `app/main.qc` due to 1 error in `FILE`
"
    );
    // The first place too.
    let text = "[project]\nname = \"one\"\nversion = \"1.0.0\"\nname = \"two\"\n";
    assert_eq!(
        errors_of("line", text).split("\n\n").next().unwrap(),
        "error[project]: `name` is there twice
 --> FILE:4:1
  |
2 | name = \"one\"
  | ---- first one
...
4 | name = \"two\"
  | ^^^^
  |
  = hint: remove one of the two"
    );
}

#[test]
fn keys_that_do_not_exist_or_do_nothing_yet() {
    let dependencies = (
        "`[dependencies]` is not supported yet",
        "remove it. Programs can import `std` and the files of their own project. It will come with `qclang fetch`",
    );
    // The example in the plan for 1.0.
    let rfc = include_str!("../../docs/development/rfc-standalone-v1-architecture.md");
    let (_, example) = rfc.split_once("```toml").unwrap();
    let (example, _) = example.split_once("```").unwrap();
    shows(
        "keys",
        example.trim_start(),
        &[(dependencies.0, "6:2", dependencies.1)],
    );
    shows(
        "keys",
        "[project]\nnmae = \"a\"\nVersion = \"1.0.0\"\nlicense = \"MIT\"\n",
        &[
            ("unknown key `nmae`", "2:1", "did you mean `name`?"),
            ("unknown key `Version`", "3:1", "did you mean `version`?"),
            (
                "unknown key `license`",
                "4:1",
                "`[project]` has: name, version, main",
            ),
        ],
    );
    shows(
        "keys",
        "[projet]\nname = \"a\"\n\n[tool.x]\ny = 1\n",
        &[
            ("unknown key `projet`", "1:2", "did you mean `project`?"),
            (
                "unknown key `tool`",
                "4:2",
                "there is only the table `[project]`",
            ),
        ],
    );
    shows(
        "keys",
        "main = \"main.qc\"\nname = \"a\"\n",
        &[
            (
                "`main` has to stand below `[project]`",
                "1:1",
                "write `[project]` in the line above it",
            ),
            (
                "`name` has to stand below `[project]`",
                "2:1",
                "write `[project]` in the line above it",
            ),
        ],
    );
}

#[test]
fn something_is_missing_or_there_twice() {
    let missing = (
        "`[project]` is missing",
        "1:1",
        "write `[project]`, and `name = \"repetition\"` below it",
    );
    shows("missing", "", &[missing]);
    shows("missing", "# nothing\n", &[missing]);
    shows(
        "missing",
        "# a project\n[project]\nversion = \"1.0.0\"\n",
        &[(
            "the project has no `name`",
            "2:2",
            "write `name = \"repetition\"` below `[project]`",
        )],
    );
    let hint = "remove one of the two";
    shows(
        "missing",
        "[project]\nname = \"a\"\n[project]\nversion = \"1.0.0\"\n",
        &[("`project` is there twice", "3:1", hint)],
    );
    shows(
        "missing",
        "project.name = \"a\"\n[project]\nversion = \"1.0.0\"\n",
        &[("`project` is there twice", "2:2", hint)],
    );
}

#[test]
fn values_have_to_be_right() {
    let name = "write `name = \"repetition\"`";
    let version = "write `version = \"0.1.0\"`";
    shows(
        "values",
        "[project]\nname = 3\nversion = [1, 0, 0]\n",
        &[
            ("`name` has to be text in quotes, not a number", "2:8", name),
            (
                "`version` has to be text in quotes, not a list",
                "3:11",
                version,
            ),
        ],
    );
    shows(
        "values",
        "[project]\nname = true\nversion = { a = 1 }\n",
        &[
            (
                "`name` has to be text in quotes, not `true` or `false`",
                "2:8",
                name,
            ),
            (
                "`version` has to be text in quotes, not a table",
                "3:11",
                version,
            ),
        ],
    );
    for (text, kind) in [("project = \"a\"\n", "text"), ("[[project]]\n", "a list")] {
        let message = format!("`project` has to be a table, not {kind}");
        let place = if text.starts_with('[') { "1:3" } else { "1:1" };
        let hint = "write `[project]` in a line of its own";
        shows("values", text, &[(&message, place, hint)]);
    }

    let hint = "use letters from a to z, digits, `-` and `_`, and start with a letter";
    shows(
        "values",
        "[project]\nname = \"\"\n",
        &[("the name of the project is empty", "2:8", hint)],
    );
    for name in [
        "my project",
        "1st",
        "-a",
        "_a",
        "a.b",
        "a/b",
        "../a",
        "é",
        "a\\u0000",
    ] {
        shows(
            "values",
            &format!("[project]\nname = \"{name}\"\n"),
            &[("this cannot be the name of a project", "2:9", hint)],
        );
    }
    shows(
        "values",
        "[project]\nname = \"std\"\n",
        &[(
            "a project cannot be called `std`, which is the library of the compiler",
            "2:9",
            "give it another name",
        )],
    );
    let hint = "write three numbers without zeros in front of them, as in `0.1.0`";
    for version in [
        "",
        "1",
        "1.0",
        "1.0.0.0",
        "1.0.0-beta",
        "v1.0.0",
        "01.0.0",
        "1..0",
        "1.0.x",
        " 1.0.0",
        "+1.0.0",
        "1.0.٣",
        "^1.2.0",
    ] {
        // The place is the text between the quotes, if there is one.
        let place = if version.is_empty() { "3:11" } else { "3:12" };
        shows(
            "values",
            &format!("[project]\nname = \"a\"\nversion = \"{version}\"\n"),
            &[("this is not a version of a project", place, hint)],
        );
    }

    let dir = folder("right_values", &[("main.qc", ALONE)]);
    for text in [
        "[project]\nname = \"a\"\n",
        "[project]\nname = 'Two-Qubits_2'\nversion = '10.0.21'\n",
        "project.name = \"a\"\n",
        "project = { name = \"a\", version = \"0.0.0\" } # in one line\n",
        "# The spelling of a key can be quoted\n[ \"project\" ]\n\"name\" = \"a\"",
    ] {
        write(&dir, "qclang.toml", text);
        works(&dir, &["check", "main.qc"]);
    }
}

/// These do not depend on the files, so every command finds them.
#[test]
fn the_path_of_main_has_to_be_right() {
    let example = "write the path from the folder of `qclang.toml`, as in `src/main.qc`";
    let special = "between quotes, `\\` starts a special character. In a path, write `/`";
    let quotes = "write `main = \"src/main.qc\"`";
    let rename = "rename the file. Letters, digits, `_` and `-` work everywhere";
    let absolute = "`main` cannot be an absolute path";
    for (main, message, column, hint) in [
        ("\"\"", "the path is empty", 8, example),
        ("\"/src/main.qc\"", absolute, 9, example),
        ("\"C:/src/main.qc\"", absolute, 9, example),
        ("\"c:main.qc\"", absolute, 9, example),
        ("'\\\\server\\x\\main.qc'", absolute, 9, example),
        ("\"https://example.org/main.qc\"", absolute, 9, example),
        ("\"../main.qc\"", "`main` cannot contain `..`", 9, example),
        (
            "\"src/../../main.qc\"",
            "`main` cannot contain `..`",
            9,
            example,
        ),
        ("\"./src/main.qc\"", "`main` cannot contain `.`", 9, example),
        (
            "\"src//main.qc\"",
            "`src//main.qc` has an empty part",
            9,
            example,
        ),
        ("\"src/\"", "`src/` has an empty part", 9, example),
        (
            "\"src/.qc\"",
            "`src/.qc` has no name in front of `.qc`",
            9,
            example,
        ),
        (
            "\"src/main\"",
            "`src/main` does not end in `.qc`",
            9,
            "`main` is the QCLang file with the function `main`",
        ),
        (
            "\"src/main.QC\"",
            "`src/main.QC` does not end in `.qc`",
            9,
            "`main` is the QCLang file with the function `main`",
        ),
        (
            "'src\\main.qc'",
            "write `/` between folders, not `\\`",
            9,
            "`main = \"src/main.qc\"` works on every system",
        ),
        // What people on Windows write. The second one is a tab.
        (
            "\"src\\main.qc\"",
            "invalid escape character in string: `m`",
            13,
            special,
        ),
        (
            "\"src\\test.qc\"",
            "there is an invisible character in this path",
            9,
            special,
        ),
        (
            "\"src/a?.qc\"",
            "`?` cannot be part of a file name on every system",
            9,
            rename,
        ),
        (
            "'src/\".qc'",
            "`\"` cannot be part of a file name on every system",
            9,
            rename,
        ),
        ("src/main.qc", "`main` has to be text in quotes", 8, quotes),
        (
            "[\"a.qc\"]",
            "`main` has to be text in quotes, not a list",
            8,
            quotes,
        ),
    ] {
        let text = format!("[project]\nname = \"a\"\nmain = {main}\n");
        shows("main", &text, &[(message, &format!("3:{column}"), hint)]);
    }

    // Whether there is such a file only matters for `qclang build`.
    let dir = folder("right_main", &[("main.qc", ALONE)]);
    for main in ["src/main.qc", "main.qc", "a b/é.qc", "..x/a..qc"] {
        let text = format!("[project]\nname = \"a\"\nmain = \"{main}\"\n");
        write(&dir, "qclang.toml", text);
        works(&dir, &["check", "main.qc"]);
    }
}

#[test]
fn text_that_is_not_toml() {
    // The most likely mistake. The parser alone would say "expected newline, found a period".
    let hint = "write `version = \"0.1.0\"`";
    for (text, place) in [
        ("[project]\nname = \"a\"\nversion = 0.1.0\n", "3:11"),
        ("[project]\nversion=1.2.3 # soon\n", "2:9"),
        ("[project]\nversion = 2026-12-30\n", "2:11"),
        ("[project]\nversion = v1\n", "2:11"),
    ] {
        let message = "`version` has to be text in quotes";
        shows("broken", text, &[(message, place, hint)]);
    }
    // A comment is not underlined.
    let shown = errors_of("broken", "[project]\nversion=1.2.3 # soon\n");
    let marked = "\n2 | version=1.2.3 # soon\n  |         ^^^^^\n";
    assert!(shown.contains(marked), "{shown}");
    let hint = "write `name = \"repetition\"`";
    for text in ["[project]\nname = abc\n", "[project]\nname = “abc”\n"] {
        shows(
            "broken",
            text,
            &[("`name` has to be text in quotes", "2:8", hint)],
        );
    }

    let hint = "the file has the line `[project]`, and lines such as `name = \"repetition\"`";
    for (text, message, place) in [
        (
            "[project\nname = \"a\"\n",
            "expected a right bracket, found a newline",
            "1:9",
        ),
        (
            "[project]\nname: \"a\"\n",
            "expected an equals, found a colon",
            "2:5",
        ),
        (
            "[project]\nname = \"a\nversion = \"1.0.0\"\n",
            "invalid character in string: `\\n`",
            "2:10",
        ),
        ("// a project\n", "unexpected character found: `/`", "1:1"),
        // Columns count characters, as in programs.
        (
            "[project]\nname = \"é\" é\n",
            "unexpected character found: `é`",
            "2:12",
        ),
        ("[project]\nname =", "the file ends too early", "2:7"),
        (
            "[project",
            "expected a right bracket, found the end of the file",
            "1:9",
        ),
    ] {
        shows("broken", text, &[(message, place, hint)]);
    }
    let deep = format!("a = {}", "[".repeat(100_000));
    let shown = errors_of("broken", deep);
    let expected = "error[project]: input exceeds the maximum allowed nesting depth\n";
    assert!(shown.starts_with(expected), "{shown:.200}");
}

/// A project can come from somebody else, and these characters could change the terminal.
#[test]
fn messages_have_no_control_characters() {
    for text in [
        "[project]\nname = \"a\u{1b}[2Jb\"\n",
        "[project]\nname = \"a\" \u{1b}[2J\n",
        // The name of a key can hide them.
        "[project]\nname = \"a\"\n\"b\\u001b[2J\\u202e\" = 1\n",
        "[project]\n\"b\\u001b[2J\" = 1\n\"b\\u001b[2J\" = 1\n",
        "[project]\nname = \"a\"\n[\"b\\n\\u001b[2J\"]\n",
    ] {
        let shown = errors_of("control", text);
        let control = |c: char| (c.is_control() && c != '\n') || c == '\u{202e}';
        assert!(!shown.contains(control), "{text:?}: {shown:?}");
        assert!(shown.contains('\u{fffd}'), "{text:?}: {shown:?}");
    }
}

#[test]
fn places_are_right_with_every_line_ending() {
    let text = "# é\n[project]\nname = \"a\"\nversion = \"1.2\"\nnmae = 3\nmain = \"x\"\n";
    let unix = errors_of("endings", text);
    for place in ["4:12", "5:1", "6:9"] {
        assert!(unix.contains(&format!(" --> FILE:{place}\n")), "{unix}");
    }
    let windows = text.replace('\n', "\r\n");
    assert_eq!(errors_of("endings", &windows), unix);
    // Some editors start a file with an invisible mark. It is no part of the first line.
    assert_eq!(errors_of("endings", format!("\u{feff}{windows}")), unix);
    let first = "nmae = 3\n";
    let marked = errors_of("endings", format!("\u{feff}{first}"));
    assert_eq!(marked, errors_of("endings", first));
    assert!(marked.contains(" --> FILE:1:1\n"), "{marked}");

    // Also for text that is not TOML, with one error in the last line.
    let text = "# é\n[project]\nname = \"a\"\nversion \"1.2.3\"\n";
    let unix = errors_of("endings", text);
    assert!(unix.contains(" --> FILE:4:9\n"), "{unix}");
    assert!(
        unix.contains("\n4 | version \"1.2.3\"\n  |         ^\n"),
        "{unix}"
    );
    assert_eq!(errors_of("endings", text.replace('\n', "\r\n")), unix);
}

#[test]
fn a_file_that_cannot_be_read() {
    let dir = folder("unreadable", &[("app/main.qc", ALONE)]);
    let file = full(&dir, "qclang.toml");
    let shows = |reason: &str, hint: &str| {
        let expected = format!(
            "error[project]: cannot read `{file}`: {reason}
 = hint: {hint}

error: could not compile `app/main.qc` due to 1 error in `{file}`
"
        );
        assert_eq!(fails(&dir, &["check", "app/main.qc"]), expected);
    };
    fs::create_dir(&file).unwrap();
    shows(
        "it is a folder",
        "a project is described by a text file with this name. Rename this one",
    );
    fs::remove_dir(&file).unwrap();

    // Nothing of the text is shown. Windows PowerShell writes files like the first one.
    let utf16: Vec<u8> = "\u{feff}SECRET = \"é\"\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    for bytes in [utf16.as_slice(), b"[project]\nname = \"\xe9\"\n", b"\xff"] {
        fs::write(&file, bytes).unwrap();
        shows("it is not UTF-8 text", "save the file as UTF-8");
    }

    let limit = 1024 * 1024;
    let comment = |length: usize| PROJECT.to_string() + "#" + &"x".repeat(length);
    fs::write(&file, comment(limit)).unwrap();
    shows(
        "it is larger than 1 MiB",
        "it only describes the project, in a few lines",
    );
    fs::write(&file, comment(limit - PROJECT.len() - 1)).unwrap();
    works(&dir, &["check", "app/main.qc"]);
}

#[cfg(unix)]
#[test]
fn files_and_folders_that_nobody_may_open() {
    use std::os::unix::fs::PermissionsExt;
    let dir = folder(
        "forbidden",
        &[
            ("qclang.toml", PROJECT),
            ("x.qc", X),
            ("locked/qclang.toml", PROJECT),
            ("locked/in/main.qc", ALONE),
        ],
    );
    let file = dir.join("locked/qclang.toml");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::File::open(&file).is_ok() {
        eprintln!("not tested, because this user may open every file");
        return;
    }
    let text = fails(&dir, &["check", "locked/in/main.qc"]);
    let start = format!(
        "error[project]: cannot read `{}`: Permission denied",
        full(&dir, "locked/qclang.toml")
    );
    assert!(text.starts_with(&start), "{text}");

    // The search ends at a folder that the user may not look into, although there is a project
    // above it. What is in it cannot be known, so the program can import less and not more.
    let sh = |program: &str| {
        let script = "chmod 000 ..; \"$0\" --color never check \"$1\"; s=$?; chmod 700 ..; exit $s";
        let o = Command::new("sh")
            .current_dir(dir.join("locked/in"))
            .args(["-c", script, env!("CARGO_BIN_EXE_qclang"), program])
            .output()
            .unwrap();
        (
            o.status.code().unwrap(),
            String::from_utf8(o.stderr).unwrap(),
        )
    };
    let (status, text) = sh("main.qc");
    assert_eq!(status, 0, "{text}");
    write(
        &dir,
        "locked/in/up.qc",
        format!("import \"../../x.qc\";\n{ALONE}"),
    );
    let (status, text) = sh("up.qc");
    assert_eq!(status, 1, "{text}");
    assert!(
        text.contains("`../../x.qc` is outside the folder of the program"),
        "{text}"
    );
}

#[test]
fn another_spelling_of_the_name() {
    let dir = folder("spelling", &TWO_FOLDERS[1..]);
    write(&dir, "QCLang.toml", PROJECT);
    let text = fails(&dir, &["check", "app/main.qc"]);
    if dir.join("qclang.toml").exists() {
        // Windows and macOS find it all the same.
        let expected = format!(
            "error[project]: `{}` has to be spelled `qclang.toml`
 = hint: rename it. On Linux, a file with another spelling is not found

error: could not compile `app/main.qc` due to 1 error in `{}`
",
            full(&dir, "QCLang.toml"),
            full(&dir, "qclang.toml")
        );
        assert_eq!(text, expected);
    } else {
        assert!(
            text.contains("is outside the folder of the program"),
            "{text}"
        );
        // Next to the right one, it is any other file.
        write(&dir, "qclang.toml", PROJECT);
        works(&dir, &["check", "app/main.qc"]);
    }
}

#[test]
fn a_broken_file_stops_every_program_of_the_project() {
    let dir = folder("stops", &[("a/one.qc", ALONE), ("a/two.qc", ALONE)]);
    // A test that expects an error does not expect this one.
    let expects = format!("// expect-error: unknown key\n{ALONE}");
    write(&dir, "a/wrong.qc", expects);
    let before = works(&dir, &["check", "a/one.qc"]);
    assert!(before.contains("Checked a/one.qc\n"), "{before}");

    write(
        &dir,
        "qclang.toml",
        "[project]\nname = \"a\"\nshots = 1000\n",
    );
    let file = full(&dir, "qclang.toml");
    let once = format!("error[project]: unknown key `shots`\n --> {file}:3:1\n");
    for args in [
        &["check", "a/one.qc", "a/two.qc"][..],
        &["compile", "a/one.qc", "a/two.qc"],
        &["compile", "a/one.qc", "a/two.qc", "-o", "out"],
        &["run", "a/one.qc"],
        &["run", "a/one.qc", "--provider", "local"],
        &["test", "a"],
        &["test", "a", "--quiet"],
    ] {
        let text = fails(&dir, args);
        assert_eq!(text.matches(&once).count(), 1, "{args:?}: {text}");
        assert_eq!(text.matches("error[").count(), 1, "{args:?}: {text}");
        if args[0] == "test" {
            for name in ["one.qc", "two.qc", "wrong.qc"] {
                let line = format!("FAIL  {name:8}  its `qclang.toml` has 1 error\n");
                assert!(text.contains(&line), "{text}");
            }
        } else {
            for name in args.iter().filter(|name| name.ends_with(".qc")) {
                let line =
                    format!("error: could not compile `{name}` due to 1 error in `{file}`\n");
                assert!(text.contains(&line), "{text}");
            }
        }
    }
    let mut left: Vec<_> = fs::read_dir(dir.join("a")).unwrap().collect();
    left.retain(|entry| entry.as_ref().unwrap().file_name() != "x");
    assert_eq!(left.len(), 3, "nothing was written");

    // The report names the file.
    fails(&dir, &["test", "a", "--report"]);
    let report = fs::read_to_string(dir.join("test_report.json")).unwrap();
    let report: serde_json::Value = serde_json::from_str(&report).unwrap();
    let text = report["results"][0]["errors"][0].as_str().unwrap();
    let start = format!("Project error in {file} at line 3:1: Unknown key `shots`");
    assert!(text.starts_with(&start), "{text}");
}

#[test]
fn a_folder_without_a_real_path_is_no_project() {
    // For example a program that comes through a pipe.
    assert!(Folder::of(Path::new("missing/folder/main.qc")).is_ok());
}

/// The examples for users have to be right.
#[test]
fn the_examples_in_the_documentation() {
    let docs = include_str!("../../docs/language/modules.md").replace("\r\n", "\n");
    let (_, example) = docs.split_once("```toml").unwrap();
    let (example, _) = example.split_once("```").unwrap();
    let dir = folder("docs", &TWO_FOLDERS[1..]);
    write(&dir, "qclang.toml", example);
    works(&dir, &["check", "app/main.qc"]);
    write(&dir, "qclang.toml", "[project]\nnmae = \"repetition\"\n");
    let text = fails(&dir, &["check", "app/main.qc"]);
    let text = text.replace(&full(&dir, "qclang.toml"), "/work/repetition/qclang.toml");
    assert!(docs.contains(&format!("```text\n{text}```\n")), "{text}");
}

/// The browser has no files, so its program does not need a parser for them.
#[test]
fn the_web_assembly_does_not_contain_the_parser() {
    let lock = include_str!("../../wasm/Cargo.lock");
    assert!(lock.contains("qclang_compiler"));
    assert!(!lock.contains("toml-span"));
}
