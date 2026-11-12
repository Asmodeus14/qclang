//! Invalid programs: every file in `tests/ui/fail` starts with
//! `// expect-error: <text>` and must fail to compile with a diagnostic that
//! contains `<text>`. The same convention is understood by `qclang test`.
use qclang_compiler::Compiler;
use std::fs;
use std::path::Path;

fn check_dir(dir: &Path) -> usize {
    let mut count = 0;
    let mut failures = Vec::new();
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries
        .iter()
        .filter(|p| p.extension().is_some_and(|x| x == "qc"))
    {
        count += 1;
        let source = fs::read_to_string(path).unwrap();
        let expected = source
            .lines()
            .next()
            .and_then(|l| l.strip_prefix("// expect-error:"))
            .unwrap_or_else(|| panic!("{} lacks an `// expect-error:` header", path.display()))
            .trim()
            .to_string();
        match Compiler::compile_with_stats(&source, false) {
            Ok(_) => failures.push(format!(
                "{}: compiled, expected error '{}'",
                path.display(),
                expected
            )),
            Err(errors) if errors.iter().any(|e| e.contains(&expected)) => {}
            Err(errors) => failures.push(format!(
                "{}: expected '{}', got:\n  {}",
                path.display(),
                expected,
                errors.join("\n  ")
            )),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    count
}

#[test]
fn invalid_programs_are_rejected_with_the_expected_error() {
    let n = check_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ui/fail"));
    assert!(n >= 20);
}

#[test]
fn documented_invalid_examples_are_rejected() {
    check_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/invalid"));
}
