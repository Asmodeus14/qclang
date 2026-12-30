//! `qclang` with programs of several files, and with files that have no `main`.
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// `main.qc` and `other.qc` both import `lib/flips.qc`.
fn project(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("lib")).unwrap();
    let program = |call: &str| {
        format!(
            "import \"lib/flips.qc\";
import std::states;
fn main() -> int {{
    qreg q[3] = |000>;
    states::ghz3(q);
    {call};
    cbit c = measure(q[0]);
    return 0;
}}
"
        )
    };
    write(&dir, "main.qc", &program("flips::flip(q[0])"));
    write(&dir, "other.qc", &program("flips::twice(q[0])"));
    write(&dir, "lib/flips.qc", FLIPS);
    dir
}

const FLIPS: &str = "pub fn flip(inout a: qubit) given 0 expect 1: 100% { X(a); }
pub fn twice(inout a: qubit) given any expect same as input { flip(a); flip(a); }
";

fn write(dir: &Path, name: &str, text: &str) {
    fs::write(dir.join(name), text).unwrap();
}

/// The exit status, stdout and stderr, with `/` in every path.
fn run(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_qclang"))
        .current_dir(dir)
        .args(["--color", "never"])
        .args(args)
        .output()
        .expect("failed to run qclang");
    let text = |bytes: &[u8]| {
        let text = String::from_utf8_lossy(bytes).replace('\\', "/");
        // The time is different every time.
        let words = text.split(' ').map(|word| {
            let digits = word.trim_end_matches(',').strip_suffix('s');
            match digits.is_some_and(|d| d.parse::<f64>().is_ok()) {
                true => word.replace(|c: char| c.is_ascii_digit(), "0"),
                false => word.to_string(),
            }
        });
        words.collect::<Vec<_>>().join(" ")
    };
    (o.status.code().unwrap(), text(&o.stdout), text(&o.stderr))
}

/// All files in `dir`, sorted.
fn files(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(next) = todo.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            match path.is_dir() {
                true => todo.push(path),
                false => {
                    let name = path.strip_prefix(dir).unwrap().to_str().unwrap();
                    found.push(name.replace('\\', "/"));
                }
            }
        }
    }
    found.sort();
    found
}

const NO_MAIN: &str = "error[circuit]: the program has no `main` function\n";

#[test]
fn check_accepts_a_file_without_main() {
    let dir = project("cli_modules_check");
    assert_eq!(
        run(&dir, &["check", "lib/flips.qc"]),
        (
            0,
            String::new(),
            "     Checked lib/flips.qc (no `main`)\n    Finished 1 file in 0.00s, 2 promises kept\n"
                .to_string()
        )
    );
    // Also without `pub`, and an empty one.
    write(&dir, "private.qc", "fn f() -> int { return 1; }");
    write(&dir, "empty.qc", "");
    let (status, _, err) = run(&dir, &["check", "private.qc", "empty.qc", "main.qc"]);
    assert_eq!(status, 0, "{err}");
    assert!(err.contains("Checked empty.qc (no `main`)\n"), "{err}");
    assert!(err.contains("Checked main.qc\n"), "{err}");
    // Its mistakes are still found.
    write(&dir, "lib/flips.qc", &FLIPS.replace("X(a)", "Z(a)"));
    let (status, _, err) = run(&dir, &["check", "lib/flips.qc"]);
    assert_eq!(status, 1);
    assert!(err
        .starts_with("error[promise]: 'flip' does not do what it promises\n --> lib/flips.qc:1:"));
}

#[test]
fn compile_and_run_need_a_main() {
    let dir = project("cli_modules_need_main");
    for args in [&["compile", "lib/flips.qc"][..], &["run", "lib/flips.qc"]] {
        let (status, out, err) = run(&dir, args);
        assert_eq!((status, out.as_str()), (1, ""), "{err}");
        assert!(err.starts_with(NO_MAIN), "{err}");
        let hint = "= hint: compile the program that imports this file. `qclang check` also takes a file without `main`\n";
        assert!(err.contains(hint), "{err}");
    }
    write(&dir, "private.qc", "fn f() -> int { return 1; }");
    let (_, _, err) = run(&dir, &["compile", "private.qc"]);
    assert!(
        err.contains("= hint: the output is the circuit of `main`: add "),
        "{err}"
    );
    assert_eq!(
        files(&dir),
        ["lib/flips.qc", "main.qc", "other.qc", "private.qc"]
    );
}

#[test]
fn compile_writes_one_file_for_each_program() {
    let dir = project("cli_modules_compile");
    let (status, _, err) = run(
        &dir,
        &["compile", "main.qc", "other.qc", "-f", "both", "-o", "out"],
    );
    assert_eq!(status, 0, "{err}");
    let out = ["main.json", "main.qasm", "other.json", "other.qasm"];
    assert_eq!(files(&dir.join("out")), out);
    assert_eq!(files(&dir).len(), 7, "nothing for the library");
    let qasm = fs::read_to_string(dir.join("out/main.qasm")).unwrap();
    assert!(
        qasm.ends_with("cx q[1], q[2];\nx q[0];\nc[0] = measure q[0];\n"),
        "{qasm}"
    );
    let json = fs::read_to_string(dir.join("out/main.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    // Those of the library are not in it.
    assert_eq!(
        json["promises"],
        serde_json::json!({"kept": 2, "unchecked": 0})
    );

    // Both programs would write the same file, whatever they import.
    fs::create_dir(dir.join("b")).unwrap();
    write(&dir, "b/main.qc", "fn main() -> int { return 0; }");
    let (status, _, err) = run(&dir, &["compile", "main.qc", "main.qc", "-o", "again"]);
    assert_eq!(status, 1);
    assert!(err.contains("would write the same `.qasm` file"), "{err}");
    let (status, _, err) = run(&dir, &["compile", "main.qc", "b/main.qc", "-o", "again"]);
    assert_eq!(status, 0, "{err}");
    assert_eq!(files(&dir.join("again")), ["b/main.qasm", "main.qasm"]);
}

/// Each file has its own folder as the root, exactly as if it were compiled alone.
#[test]
fn every_program_has_its_own_root_folder() {
    let dir = project("cli_modules_roots");
    write(
        &dir,
        "lib/up.qc",
        "import \"../other.qc\";\nfn main() -> int { return 0; }",
    );
    write(
        &dir,
        "lib/near.qc",
        "import \"flips.qc\";\nfn main() -> int { return 0; }",
    );
    let (status, _, err) = run(&dir, &["check", "main.qc", "lib/near.qc", "lib/up.qc"]);
    assert_eq!(status, 1);
    assert!(err.contains("Checked main.qc\n"), "{err}");
    assert!(err.contains("Checked lib/near.qc\n"), "{err}");
    let error =
        "error[import]: `../other.qc` is outside the folder of the program\n --> lib/up.qc:1:8\n";
    assert!(err.contains(error), "{err}");
    assert!(err.ends_with("\nerror: 1 of 3 files failed\n"), "{err}");
    // Another folder to start from changes nothing.
    let (status, _, err) = run(&dir.join("lib"), &["check", "../main.qc", "./near.qc"]);
    assert_eq!(status, 0, "{err}");
    let full = dir.join("main.qc");
    let (status, _, err) = run(&dir.join("lib"), &["check", full.to_str().unwrap()]);
    assert_eq!(status, 0, "{err}");
}

#[test]
fn messages_show_imported_files_like_the_program() {
    let dir = project("cli_modules_names");
    write(
        &dir,
        "lib/flips.qc",
        "pub fn flip(inout a: qubit) { X(b); }",
    );
    let full = dir.join("main.qc").to_str().unwrap().replace('\\', "/");
    let folder = full.strip_suffix("main.qc").unwrap().to_string();
    for (from, program, shown) in [
        (dir.clone(), "main.qc", ""),
        (dir.clone(), "./main.qc", "./"),
        (dir.join("lib"), "../main.qc", "../"),
        (dir.join("lib"), full.as_str(), folder.as_str()),
    ] {
        let (_, _, err) = run(&from, &["check", program]);
        let place = format!(" --> {shown}lib/flips.qc:1:33\n");
        assert!(err.contains(&place), "{err}");
        let note = format!("= note: imported at {shown}main.qc:1:8\n");
        assert!(err.contains(&note), "{err}");
    }
}

#[test]
fn a_shared_file_counts_once() {
    let dir = project("cli_modules_shared");
    // 2 of `flips.qc`, however many programs import it, or if it is also named.
    for args in [
        &["check", "main.qc", "other.qc"][..],
        &["check", "main.qc", "other.qc", "lib/flips.qc"],
        &["check", "lib/flips.qc", "main.qc"],
        &["compile", "main.qc", "other.qc", "-o", "out"],
    ] {
        let (status, _, err) = run(&dir, args);
        assert_eq!(status, 0, "{err}");
        assert!(err.ends_with("in 0.00s, 2 promises kept\n"), "{err}");
    }

    let zeros = "0".repeat(21);
    let large = format!(
        "\npub fn large(inout q: qreg[21]) given {zeros} expect |{zeros}> {{ Z(q[0]); }}\n"
    );
    write(&dir, "lib/flips.qc", &format!("{FLIPS}{large}"));
    let warning = "warning[promise]: the promise of 'large' was not checked";
    for (args, status) in [
        (&["check", "main.qc", "other.qc"][..], 0),
        (&["check", "main.qc", "other.qc", "--fail-on-unchecked"], 1),
        (&["test", "."], 0),
        (&["test", ".", "--fail-on-unchecked"], 1),
    ] {
        let (code, out, err) = run(&dir, args);
        assert_eq!(code, status, "{err}");
        assert_eq!(err.matches(warning).count(), 1, "{err}");
        assert!(err.contains("lib/flips.qc:4:"), "{err}");
        assert!(err.contains("note: imported at "), "{err}");
        let failed = "error: 1 promise not checked, and `--fail-on-unchecked` is set\n";
        assert_eq!(err.ends_with(failed), status == 1, "{err}");
        if args[0] == "test" {
            assert!(
                out.ends_with("\n2 passed, 0 failed, 1 promise not checked\n"),
                "{out}"
            );
        } else if status == 0 {
            assert!(err.ends_with("2 promises kept, 1 not checked\n"), "{err}");
        }
    }
}

#[test]
fn the_test_command_takes_files_without_main() {
    let dir = project("cli_modules_test");
    write(&dir, "tools.qc", FLIPS);
    write(&dir, "plain.qc", "fn f() -> int { return 1; }");
    let expected = "// expect-error: at line 1:8: cannot find `missing.qc`\n";
    write(
        &dir,
        "wrong.qc",
        &format!("{expected}import \"lib/wrong.qc\";"),
    );
    write(&dir, "lib/wrong.qc", "import \"missing.qc\";");
    let missing = "// expect-error: no `main` function\nfn f() -> int { return 1; }";
    write(&dir, "missing.qc", missing);
    let (_, _, err) = run(&dir, &["compile", "main.qc"]);
    assert!(err.contains("Compiled main.qc"), "{err}");

    let (status, out, err) = run(&dir, &["test", ".", "--report"]);
    assert_eq!(status, 0, "{out}{err}");
    let table = "pass  main.qc     matches main.qasm
pass  missing.qc  rejected as expected
pass  other.qc    compiles (there is no other.qasm)
pass  plain.qc    checked (no `main`)
pass  tools.qc    checked (no `main`)
pass  wrong.qc    rejected as expected

6 passed, 0 failed
";
    assert_eq!(out, table);
    let report = || -> serde_json::Value {
        let text = fs::read_to_string(dir.join("test_report.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    };
    let json = report();
    // 2 in `lib/flips.qc` and 2 in `tools.qc`.
    assert_eq!(
        json["promises"],
        serde_json::json!({"kept": 4, "unchecked": 0})
    );
    let tools = serde_json::json!({
        "file": "tools.qc", "passed": true, "detail": "checked (no `main`)", "errors": [],
    });
    assert_eq!(json["results"][4], tools);

    // An expected circuit needs a program.
    write(&dir, "tools.qasm", "OPENQASM 3.0;");
    // An error in an imported file names that file.
    write(&dir, "lib/flips.qc", &FLIPS.replace("X(a)", "Z(a)"));
    let (status, out, err) = run(&dir, &["test", ".", "--report", "-q"]);
    assert_eq!(status, 1);
    let failed = "FAIL  main.qc     does not compile (1 error)
FAIL  other.qc    does not compile (1 error)
FAIL  tools.qc    has no `main` to compare with tools.qasm

3 passed, 3 failed
";
    assert_eq!(out, failed);
    assert!(err.contains(" --> ./lib/flips.qc:1:"), "{err}");
    let json = report();
    let errors = json["results"][0]["errors"][0]
        .as_str()
        .unwrap()
        .replace('\\', "/");
    let first =
        "Promise error in ./lib/flips.qc at line 1:29: 'flip' does not do what it promises\n";
    assert!(errors.starts_with(first), "{errors}");
}

#[test]
fn a_warning_in_an_imported_file_names_it_in_json() {
    let dir = project("cli_modules_json");
    let zeros = "0".repeat(21);
    let large = format!("pub fn flip(inout q: qubit) {{ X(q); }}\nfn large(inout q: qreg[21]) given {zeros} expect |{zeros}> {{ Z(q[0]); }}\n");
    write(&dir, "lib/flips.qc", &large);
    let (status, _, err) = run(&dir, &["compile", "main.qc", "-f", "json"]);
    assert_eq!(status, 0, "{err}");
    let json = fs::read_to_string(dir.join("main.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    let warning = json["warnings"][0].as_str().unwrap().replace('\\', "/");
    assert!(warning.starts_with("lib/flips.qc line 2:"), "{warning}");
}

#[test]
fn the_library_works_everywhere() {
    let dir = project("cli_modules_std");
    let (status, out, err) = run(
        &dir,
        &["run", "main.qc", "--provider", "local", "--shots", "50"],
    );
    assert_eq!(status, 0, "{err}");
    assert!(out.contains("measurements    1\n"), "{out}");
    let (status, out, _) = run(&dir, &["run", "main.qc", "--simulate"]);
    assert_eq!(status, 0);
    assert!(!out.is_empty());

    // Without a folder: only the library.
    let program = |import: &str, call: &str| {
        format!("import {import}; fn main() -> int {{ qreg q[3] = |000>; {call}; return 0; }}\n")
    };
    let good = program("std::gates", "gates::ccz(q[0], q[1], q[2])");
    let bad = program("\"lib/flips.qc\"", "flips::flip(q[0])");
    for (input, code) in [(good, 0), (bad, 1)] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_qclang"))
            .current_dir(&dir)
            .arg("repl")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(input.as_bytes()).unwrap();
        drop(stdin);
        let o = child.wait_with_output().unwrap();
        let err = String::from_utf8_lossy(&o.stderr);
        assert_eq!(o.status.code(), Some(code), "{err}");
        let out = String::from_utf8_lossy(&o.stdout);
        assert_eq!(out.contains("ccx q[0], q[1], q[2];"), code == 0, "{out}");
        let only = "error[import]: this program has only one file\n --> repl:1:8\n";
        assert_eq!(
            err.replace("\r\n", "\n").starts_with(only),
            code == 1,
            "{err}"
        );
    }
}

/// A program that comes through a pipe has no folder, but the library works.
#[cfg(unix)]
#[test]
fn a_program_can_come_through_a_pipe() {
    let dir = project("cli_modules_pipe");
    let good =
        "import std::states; fn main() -> int { qreg q[3] = |000>; states::ghz3(q); return 0; }";
    let bad = "import \"lib/flips.qc\"; fn main() -> int { return 0; }";
    for (input, code) in [(good, 0), (bad, 1)] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_qclang"))
            .current_dir(&dir)
            .args(["check", "/dev/stdin"])
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(input.as_bytes()).unwrap();
        drop(stdin);
        let o = child.wait_with_output().unwrap();
        let err = String::from_utf8_lossy(&o.stderr);
        assert_eq!(o.status.code(), Some(code), "{err}");
    }
}
