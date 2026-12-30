//! Golden tests: every `.qc` program must compile to exactly its checked-in
//! `.qasm` file.
//!
//! * `compiler/tests/golden/*.qc` — focused backend cases. A `.O.qc` suffix
//!   compiles with `-O`.
//! * `examples/*.qc` — the documented examples, compiled without `-O`.
//! * `examples/modules/*.qc` — a program with several files, compiled without `-O`.
//! * `tests/*.qc` — the original sample programs, compiled without `-O`.
//! * `tests/stage2/*.qc` — textbook programs with promises, compiled without `-O`.
//!
//! Regenerate expected files after an intentional output change with
//! `UPDATE_GOLDEN=1 cargo test --test golden`, then review the diff.
use qclang_compiler::disk::Folder;
use qclang_compiler::Compiler;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn qc_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", dir.display(), e))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "qc"))
        .collect();
    files.sort();
    files
}

fn normalize(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn check_dir(dir: &Path) -> usize {
    let update = std::env::var_os("UPDATE_GOLDEN").is_some();
    let files = qc_files(dir);
    assert!(!files.is_empty(), "no .qc files in {}", dir.display());
    let mut failures = Vec::new();

    for path in &files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let optimize = name.ends_with(".O.qc");
        let source = fs::read_to_string(path).unwrap();
        let folder = Folder::of(path).unwrap();
        let build = Compiler::build_files(folder.start(&name, &source), &folder, optimize, true);
        let qasm = match build.result {
            Ok(res) => res.unwrap().qasm,
            Err(e) => {
                failures.push(format!("{}: failed to compile: {:?}", name, e));
                continue;
            }
        };
        let golden = path.with_extension("qasm");
        if update {
            fs::write(&golden, &qasm).unwrap();
            continue;
        }
        match fs::read_to_string(&golden) {
            Ok(expected) if normalize(&expected) == qasm => {}
            Ok(expected) => failures.push(format!(
                "{}: output differs from {}\n--- expected\n{}\n--- actual\n{}",
                name,
                golden.display(),
                expected,
                qasm
            )),
            Err(_) => failures.push(format!(
                "{}: missing {} (run with UPDATE_GOLDEN=1)",
                name,
                golden.display()
            )),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
    files.len()
}

#[test]
fn backend_golden_cases() {
    check_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden"));
}

#[test]
fn documented_examples() {
    check_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples"));
}

#[test]
fn documented_example_with_several_files() {
    check_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/modules"));
}

#[test]
fn sample_programs() {
    check_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests"));
}

#[test]
fn textbook_programs() {
    check_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/stage2"));
}

#[test]
fn golden_qasm_uses_only_declared_registers_and_stdgates() {
    // Structural validation of every golden file, independent of the compiler.
    const GATES: [&str; 24] = [
        "h", "x", "y", "z", "s", "sdg", "t", "tdg", "sx", "p", "rx", "ry", "rz", "cx", "cy", "cz",
        "ch", "cp", "crx", "cry", "crz", "swap", "ccx", "cswap",
    ];
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dirs = [
        "tests/golden",
        "../examples",
        "../examples/modules",
        "../tests",
        "../tests/stage2",
    ];
    for dir in dirs.map(|d| root.join(d)) {
        for qc in qc_files(&dir) {
            let qasm = normalize(&fs::read_to_string(qc.with_extension("qasm")).unwrap());
            let mut lines = qasm
                .lines()
                .filter(|l| !l.starts_with("//") && !l.is_empty());
            assert_eq!(lines.next(), Some("OPENQASM 3.0;"));
            assert_eq!(lines.next(), Some("include \"stdgates.inc\";"));
            // The kind and size of each register, by its name.
            let mut registers: HashMap<&str, (&str, usize)> = HashMap::new();
            for line in lines {
                let line = line.trim().trim_end_matches(';');
                let declares = ["qubit", "bit"].iter().find_map(|kind| {
                    let (size, name) = line.strip_prefix(kind)?.split_once(' ')?;
                    // Always with a size: Qiskit leaves a bare `bit r;` out of the counts.
                    let size = size.strip_prefix('[')?.strip_suffix(']')?;
                    Some((name, (*kind, size.parse().unwrap())))
                });
                if let Some((name, register)) = declares {
                    let other = registers.insert(name, register);
                    assert!(other.is_none(), "{}: {} twice", qc.display(), name);
                    continue;
                }
                let check = |operand: &str, kind: &str| {
                    let (name, index) = operand.trim().split_once('[').unwrap();
                    let index: usize = index.strip_suffix(']').unwrap().parse().unwrap();
                    let register = registers.get(name);
                    let fits = register.is_some_and(|(k, size)| *k == kind && index < *size);
                    assert!(fits, "{}: {} in {}", qc.display(), operand, line);
                };
                if line == "}" || line == "} else {" {
                    continue;
                }
                if let Some(condition) = line.strip_prefix("if (") {
                    let (bit, value) = condition.split_once(" == ").unwrap();
                    check(bit, "bit");
                    // The only comparison of a bit that Qiskit can read.
                    assert!(value == "true) {" || value == "false) {", "{}", line);
                    continue;
                }
                if let Some((c, q)) = line.split_once(" = measure ") {
                    check(q, "qubit");
                    check(c, "bit");
                    continue;
                }
                let (head, args) = line.split_once(' ').unwrap();
                let name = head.split('(').next().unwrap();
                assert!(
                    GATES.contains(&name),
                    "{}: unknown gate in {}",
                    qc.display(),
                    line
                );
                let qs: Vec<&str> = args.split(',').map(str::trim).collect();
                qs.iter().for_each(|q| check(q, "qubit"));
                let mut dedup = qs.clone();
                dedup.sort();
                dedup.dedup();
                assert_eq!(
                    dedup.len(),
                    qs.len(),
                    "{}: repeated operand in {}",
                    qc.display(),
                    line
                );
            }
        }
    }
}
