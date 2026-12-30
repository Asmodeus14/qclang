//! Every function of the library in `std/`. Programs do not check its promises again, so this is
//! the place where all of them are checked.
use qclang_compiler::ast::{Expect, Function, Given, Promise};
use qclang_compiler::diagnostic::Phase;
use qclang_compiler::lexer::is_gate_name;
use qclang_compiler::modules::{NoFiles, Start, STD};
use qclang_compiler::promise::PromiseStatus;
use qclang_compiler::{Build, Compiler};
use std::fs;
use std::path::Path;

fn check(name: &str, text: &str) -> Build {
    let files = NoFiles("The library");
    Compiler::build_files(Start::text(name, text), &files, false, false)
}

/// The functions of a module.
fn functions(text: &str) -> Vec<Function> {
    Compiler::parse(text).unwrap().functions
}

/// Whether a function measures, itself or in another function of its file.
fn measures(f: &Function, file: &[Function]) -> bool {
    let body = format!("{:?}", f.body);
    let called = |g: &&Function| g.name != f.name && body.contains(&format!("Call({:?}", g.name));
    body.contains("Measure(") || file.iter().filter(called).any(|g| measures(g, file))
}

/// Every promise needs `exactly`, unless the function measures. Then it can never be part of a
/// controlled operation, which is the only place where a wrong global phase shows up.
fn is_exact_enough(f: &Function, file: &[Function]) -> bool {
    let exact = |p: &Promise| p.exactly && !matches!(p.expect, Expect::Percent(_));
    measures(f, file) || f.promises.iter().all(exact)
}

/// A line that applies a gate, or a function like a gate. Without a measurement or a `return`, the
/// function would not compile, which says nothing about its promises.
fn is_gate(line: &str) -> bool {
    let result = line.contains("measure(") || line.trim_start().starts_with("return ");
    line.starts_with("    ") && line.ends_with(");") && !result
}

#[test]
fn the_compiler_has_every_file_of_the_folder() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../std");
    let files = fs::read_dir(&folder).unwrap();
    let files = files.map(|f| f.unwrap().file_name().into_string().unwrap());
    let mut files: Vec<String> = files.collect();
    files.sort();
    let names: Vec<String> = STD.iter().map(|(name, _)| format!("{name}.qc")).collect();
    assert_eq!(files, names);
    for (name, text) in STD {
        let file = fs::read_to_string(folder.join(format!("{name}.qc"))).unwrap();
        assert_eq!(*text, file);
    }
}

#[test]
fn every_promise_is_kept() {
    for (name, text) in STD {
        let build = check(name, text);
        assert!(matches!(build.result, Ok(None)), "{name}");
        assert_eq!(build.warnings, [], "{name}");
        assert!(!build.reports.is_empty(), "{name}");
        for report in build.reports {
            assert_eq!(
                report.status,
                PromiseStatus::Kept,
                "{name}: {}",
                report.function
            );
        }
    }
}

#[test]
fn every_public_function_has_a_promise_and_a_comment() {
    for (name, text) in STD {
        let file = functions(text);
        assert!(file.iter().any(|f| f.public), "{name}");
        for f in file.iter().filter(|f| f.public) {
            let f_name = format!("{name}::{}", f.name);
            assert!(!is_gate_name(&f.name), "{f_name} is a gate");
            assert!(!f.promises.is_empty(), "{f_name} promises nothing");
            assert!(is_exact_enough(f, &file), "{f_name}: use `exactly`");
            // A promise for every input, or a comment that says why single ones are enough.
            let any = f.promises.iter().any(|p| p.given == Some(Given::Any));
            let lines: Vec<&str> = text.lines().collect();
            let above = lines[..f.span.line - 1].iter().rev();
            let comment: Vec<&&str> = above.take_while(|l| l.starts_with("//")).collect();
            assert!(!comment.is_empty(), "{f_name} has no comment");
            let says_why = comment.iter().any(|line| line.contains("input"));
            assert!(any || says_why, "{f_name}: why not `given any`?");
        }
    }
}

/// The rules for `exactly` and for gates, with functions that are not in the library.
#[test]
fn only_functions_that_measure_do_without_exactly() {
    let text = "
pub fn coin(q: qubit) -> cbit given 0 expect 0: 50%, 1: 50% {
    H(q);
    let c: cbit = measure(q);
    return c;
}
pub fn helper_measures(q: qubit) -> cbit given 0 expect 0: 50%, 1: 50% {
    return coin(q);
}
pub fn percentages(inout q: qubit) given 0 expect 0: 50%, 1: 50% {
    H(q);
}
pub fn no_exactly(inout q: qubit) given 1 expect |1> {
    Z(q);
}
pub fn right(inout q: qubit) given 1 expect exactly -|1> {
    Z(q);
}
";
    // The compiler accepts all of them. The library is stricter.
    assert!(matches!(check("rules", text).result, Ok(None)));
    let file = functions(text);
    let wrong = file.iter().filter(|f| !is_exact_enough(f, &file));
    let wrong: Vec<&str> = wrong.map(|f| f.name.as_str()).collect();
    assert_eq!(wrong, ["percentages", "no_exactly"]);

    let gates: Vec<&str> = text.lines().filter(|line| is_gate(line)).collect();
    assert_eq!(gates, ["    H(q);", "    H(q);", "    Z(q);", "    Z(q);"]);
}

/// A promise that also holds without one of the gates would not be worth much.
#[test]
fn every_gate_matters() {
    let mut left_out = 0;
    for (name, text) in STD {
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if !is_gate(line) {
                continue;
            }
            let mut without = lines.clone();
            without.remove(i);
            let errors = check(name, &without.join("\n")).result.unwrap_err();
            let broken = |e: &qclang_compiler::diagnostic::Diagnostic| e.phase == Phase::Promise;
            assert!(errors.iter().any(broken), "std/{name}.qc:{}: {line}", i + 1);
            left_out += 1;
        }
    }
    assert_eq!(left_out, 11);
}
