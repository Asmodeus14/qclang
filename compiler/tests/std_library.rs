//! Every function of the library in `std/`. Programs do not check its promises again, so this is
//! the place where all of them are checked.
use qclang_compiler::ast::{Expect, Function, Given};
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
        let public: Vec<Function> = functions(text).into_iter().filter(|f| f.public).collect();
        assert!(!public.is_empty(), "{name}");
        for f in public {
            let f_name = format!("{name}::{}", f.name);
            assert!(!is_gate_name(&f.name), "{f_name} is a gate");
            assert!(!f.promises.is_empty(), "{f_name} promises nothing");
            for promise in &f.promises {
                let exact = promise.exactly && !matches!(promise.expect, Expect::Percent(_));
                assert!(exact, "{f_name}: use `exactly`");
            }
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

/// A promise that also holds without one of the gates would not be worth much.
#[test]
fn every_gate_matters() {
    let mut left_out = 0;
    for (name, text) in STD {
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if !line.starts_with("    ") || !line.ends_with(");") {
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
