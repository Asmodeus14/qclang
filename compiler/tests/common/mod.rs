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

/// The instruction lines of a QASM program (no header, comments or declarations). The qubits and
/// bits are numbered: `q[2]` is the third qubit of the program, whatever its register is called.
pub fn body(qasm: &str) -> Vec<String> {
    Numbers::of(qasm).instructions
}

/// The registers of a QASM program: `["qubit[2] q", "bit[1] r"]`.
pub fn registers(qasm: &str) -> Vec<String> {
    let declarations = qasm.lines().filter(|line| declares(line));
    declarations
        .map(|line| line.trim_end_matches(';').to_string())
        .collect()
}

fn declares(line: &str) -> bool {
    let kinds = ["qubit[", "qubit ", "bit[", "bit "];
    kinds.iter().any(|kind| line.starts_with(kind))
}

/// A QASM program in which every qubit and bit is a number.
pub struct Numbers {
    pub qubits: usize,
    pub bits: usize,
    pub instructions: Vec<String>,
}

impl Numbers {
    pub fn of(qasm: &str) -> Self {
        let (mut qubits, mut bits) = (0, 0);
        // What `data[1]` is called here.
        let mut names = std::collections::HashMap::new();
        for register in registers(qasm) {
            let (size, name) = register.split_once("] ").expect("a size and a name");
            let (kind, size) = size.split_once('[').expect("a size");
            let (letter, count) = match kind {
                "qubit" => ('q', &mut qubits),
                _ => ('c', &mut bits),
            };
            for i in 0..size.parse().expect("a number") {
                let number = format!("{}[{}]", letter, *count);
                let old = names.insert(format!("{}[{}]", name, i), number);
                assert!(
                    old.is_none(),
                    "two registers are called {}:\n{}",
                    name,
                    qasm
                );
                *count += 1;
            }
        }
        let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let instruction = |line: &str| {
            let (mut out, mut rest) = (String::new(), line);
            while let Some(open) = rest.find('[') {
                let close = open + rest[open..].find(']').expect("a `]`") + 1;
                let start = rest[..open].rfind(|c| !is_name(c)).map_or(0, |i| i + 1);
                out += &rest[..start];
                let operand = &rest[start..close];
                out += names
                    .get(operand)
                    .unwrap_or_else(|| panic!("no {}:\n{}", operand, qasm));
                rest = &rest[close..];
            }
            out + rest
        };
        let lines = qasm.lines().map(str::trim).filter(|l| {
            !l.is_empty()
                && !l.starts_with("//")
                && !l.starts_with("OPENQASM")
                && !l.starts_with("include")
                && !declares(l)
        });
        let instructions = lines.map(instruction).collect();
        Self {
            qubits,
            bits,
            instructions,
        }
    }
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
