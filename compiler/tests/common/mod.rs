//! Shared helpers for integration tests.
#![allow(dead_code)] // each test crate uses a different subset

pub mod statevector;

use qclang_compiler::Compiler;

/// Compile without optimization.
pub fn compile(src: &str) -> Result<String, Vec<String>> {
    Compiler::compile_with_stats(src, false).map(|r| r.qasm)
}

/// Compile with `-O`.
pub fn compile_opt(src: &str) -> Result<String, Vec<String>> {
    Compiler::compile_with_stats(src, true).map(|r| r.qasm)
}

/// Compile, panicking with the diagnostics on failure.
pub fn ok(src: &str) -> String {
    compile(src).unwrap_or_else(|e| panic!("expected success, got errors:\n{}", e.join("\n")))
}

/// Assert that compilation fails with an error containing `needle`.
pub fn err(src: &str, needle: &str) -> Vec<String> {
    match compile(src) {
        Ok(qasm) => panic!(
            "expected an error containing {:?}, but compiled to:\n{}",
            needle, qasm
        ),
        Err(errors) => {
            assert!(
                errors.iter().any(|e| e.contains(needle)),
                "expected an error containing {:?}, got:\n{}",
                needle,
                errors.join("\n")
            );
            errors
        }
    }
}

/// The instruction lines of a QASM program (no header, comments or declarations).
pub fn body(qasm: &str) -> Vec<String> {
    qasm.lines()
        .map(str::trim)
        .filter(|l| {
            !l.is_empty()
                && !l.starts_with("//")
                && !l.starts_with("OPENQASM")
                && !l.starts_with("include")
                && !l.starts_with("qubit[")
                && !l.starts_with("bit[")
        })
        .map(String::from)
        .collect()
}

/// Wrap statements in `fn main() -> int { ... return 0; }`.
pub fn main_with(stmts: &str) -> String {
    format!("fn main() -> int {{\n{}\nreturn 0;\n}}\n", stmts)
}

/// Assert that a program fails with exactly these errors, as `qclang` prints them without colours.
#[track_caller]
pub fn shows(source: &str, expected: &str) {
    let errors = match Compiler::build(source, false) {
        Ok(_) => panic!("accepted:\n{}", source),
        Err(errors) => errors,
    };
    let text: Vec<String> = errors.iter().map(|e| e.render(source, "x.qc")).collect();
    let text = anstream::adapter::strip_str(&text.join("\n")).to_string();
    assert_eq!(text, expected, "\n{}", text);
}
