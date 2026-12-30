//! `&&` and `||`: which values they take, when the right side is evaluated, and what a measured bit
//! on the left side means for it.
mod common;
use common::{body, err, main_with, ok, shows};
use qclang_compiler::diagnostic::Diagnostic;
use qclang_compiler::Compiler;
use std::slice::from_ref;

/// The gates and measurements of these statements. `a`, `b` and `c` are qubits 0 to 2.
#[track_caller]
fn run(stmts: &str) -> String {
    let qubits = "qubit a = |0>; qubit b = |0>; qubit c = |0>;";
    body(&ok(&main_with(&format!("{} {}", qubits, stmts)))).join(" ")
}

/// Like [`run`], after `r` has been measured from `a`, without that measurement.
#[track_caller]
fn measured(stmts: &str) -> String {
    let all = run(&format!("H(a); let r: cbit = measure(a); {}", stmts));
    let rest = all.strip_prefix("h q[0]; c[0] = measure q[0];");
    rest.expect("starts with the measurement")
        .trim()
        .to_string()
}

/// The first error of these statements, after `r` has been measured from `a`.
#[track_caller]
fn refused(stmts: &str, needle: &str) {
    let start = "qubit a = |0>; qubit b = |0>; qubit c = |0>; H(a); let r: cbit = measure(a);";
    let errors = err(&main_with(&format!("{} {}", start, stmts)), needle);
    assert_eq!(errors.len(), 1, "{:?}", errors);
}

#[test]
fn the_results_are_those_of_and_and_or() {
    for a in [false, true] {
        for b in [false, true] {
            for (op, expected) in [("&&", a && b), ("||", a || b)] {
                let gate = run(&format!("if ({} {} {}) {{ X(a); }}", a, op, b));
                assert_eq!(gate == "x q[0];", expected, "{} {} {}", a, op, b);
            }
        }
    }
}

#[test]
fn and_binds_more_tightly_than_or() {
    // The other grouping would make each of these false.
    for condition in [
        "true || true && false",
        "false && false || true",
        "true || false && false",
        // `!`, comparisons, `&` and `|` come first.
        "!false && true",
        "!true || true",
        "1 < 2 && 3 == 3",
        "true || true & false",
        "false & false || true",
        "true | true && true",
        "1 + 1 == 2 && 2 * 2 > 3",
    ] {
        assert_eq!(
            run(&format!("if ({}) {{ X(a); }}", condition)),
            "x q[0];",
            "{}",
            condition
        );
    }
    for condition in ["!(false || true)", "(true || true) && false"] {
        assert_eq!(
            run(&format!("if ({}) {{ X(a); }}", condition)),
            "",
            "{}",
            condition
        );
    }
}

#[test]
fn a_known_left_side_can_decide_alone() {
    // The right side would be a division by zero, also inside a variable.
    for condition in [
        "false && (1 / 0 == 0)",
        "!(true || (1 / 0 == 0))",
        "z != 0 && 10 / z > 1",
        "!(z == 0 || 10 / z > 1)",
        "false && (false || 1 / 0 == 0)",
        "(false && 1 / z == 0) || (z == 1 && 1 / z == 0)",
        // The rest of a chain is skipped too.
        "z == 1 && 1 / z == 0 && 2 / z == 0",
    ] {
        let stmts = format!("let z: int = 0; if ({}) {{ X(a); }}", condition);
        assert_eq!(run(&stmts), "", "{}", condition);
        let stmts = format!(
            "let z: int = 0; let v: bool = {}; if (v) {{ X(a); }}",
            condition
        );
        assert_eq!(run(&stmts), "", "{}", condition);
    }
    for condition in [
        "true && (1 / 0 == 0)",
        "false || (1 / 0 == 0)",
        "(1 / 0 == 0) && false",
        "(1 / 0 == 0) || true",
    ] {
        let stmts = format!("if ({}) {{ }}", condition);
        err(&main_with(&stmts), "Division by zero");
    }
}

#[test]
fn single_operators_still_evaluate_both_sides() {
    for condition in [
        "false & (1 / 0 == 0)",
        "true | (1 / 0 == 0)",
        "false && true | (1 / 0 == 0) || false & (1 / 0 == 0)",
    ] {
        err(
            &main_with(&format!("if ({}) {{ }}", condition)),
            "Division by zero",
        );
    }
    assert_eq!(
        run("if (false & measure(a) == 1) { X(b); }"),
        "c[0] = measure q[0];"
    );
    err(
        &main_with("let r: cbit = 0; let b: bool = r & true;"),
        "Cannot apply logical operation to types cbit and bool",
    );
}

#[test]
fn after_a_known_left_side_the_right_side_runs_or_not_at_all() {
    let test = "if (c[0] == true) { x q[1]; }";
    for (condition, expected) in [
        (
            "n < 2 && measure(a) == 1",
            format!("c[0] = measure q[0]; {test}"),
        ),
        (
            "n > 2 || measure(a) == 1",
            format!("c[0] = measure q[0]; {test}"),
        ),
        ("n > 2 && measure(a) == 1", String::new()),
        ("n < 2 || measure(a) == 1", "x q[1];".to_string()),
        // A function with gates.
        ("n < 2 && flip(c)", "x q[2]; x q[1];".to_string()),
        ("n > 2 && flip(c)", String::new()),
        ("n < 2 || flip(c)", "x q[1];".to_string()),
    ] {
        let source = format!(
            "fn flip(inout q: qubit) -> bool {{ X(q); return true; }}\n{}",
            main_with(&format!(
                "qubit a = |0>; qubit b = |0>; qubit c = |0>; let n: int = 1; if ({}) {{ X(b); }}",
                condition
            ))
        );
        assert_eq!(body(&ok(&source)).join(" "), expected, "{}", condition);
    }
}

#[test]
fn what_the_right_side_uses_up_may_be_gone() {
    // As after an `if` that measures, also if the compiler knows what happens.
    for op in ["&&", "||"] {
        for left in ["true", "false"] {
            let stmts = format!("qubit a = |0>; if ({left} {op} measure(a) == 1) {{ }} H(a);");
            err(&main_with(&stmts), "Qubit 'a' may have been measured");
            let source = format!(
                "fn keep(q: qubit) -> bool {{ return true; }}\n{}",
                main_with(&format!(
                    "qubit a = |0>; let v: bool = {left} {op} keep(a); H(a);"
                ))
            );
            err(
                &source,
                "Use of moved quantum value 'a' (possibly moved at line 3)",
            );
        }
    }
    // The left side always runs.
    err(
        &main_with("qubit a = |0>; if (measure(a) == 1 && true) { } H(a);"),
        "Qubit 'a' used after measurement",
    );
    // Both sides of one operator, and the body after it.
    err(
        &main_with("qubit a = |0>; if (measure(a) == 1 || measure(a) == 0) { }"),
        "Qubit 'a' is measured twice",
    );
    err(
        &main_with("qubit a = |0>; if (true && measure(a) == 1) { X(a); }"),
        "Qubit 'a' may have been measured",
    );
    // An `inout` parameter has to be there on every path.
    err(
        "fn f(on: bool, inout q: qubit) -> bool { return on && measure(q) == 1; }
         fn main() -> int { return 0; }",
        "`inout` qubit 'q' is measured on one path, so the caller cannot get it back",
    );
}

#[test]
fn no_quantum_operation_depends_on_a_measured_left_side() {
    let message = "This quantum operation would run only for some measurement results";
    for right in [
        "measure(b) == 1",
        "(false || measure(b) == 1)",
        "(r == 0 & measure(b) == 1)",
        "flip(b)",
        "fresh()",
    ] {
        for op in ["&&", "||"] {
            let source = format!(
                "fn flip(inout q: qubit) -> bool {{ X(q); return true; }}
                 fn fresh() -> bool {{ qubit q = |0>; return true; }}
                 {}",
                main_with(&format!(
                    "qubit a = |0>; qubit b = |0>; H(a); let r: cbit = measure(a); if (r == 1 {op} {right}) {{ }}"
                ))
            );
            err(
                &source,
                &format!("{message}, because the `{op}` at line 4 can skip it"),
            );
        }
    }
    // Afterwards, everything is as before.
    assert_eq!(
        measured("let v: bool = r == 1 && (r == 0 || true); X(b);"),
        "x q[1];"
    );
    // The bit can also come from the same condition.
    refused(
        "if (measure(b) == 1 && measure(c) == 1) { }",
        "because the `&&` at line 2 can skip it",
    );
}

#[test]
fn the_error_shows_both_sides() {
    shows(
        "fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    H(a);
    let r: cbit = measure(a);
    if (r == 1 && measure(b) == 1) { }
    return 0;
}
",
        "error[circuit]: this quantum operation would run only for some measurement results
 --> x.qc:6:19
  |
6 |     if (r == 1 && measure(b) == 1) { }
  |                   ^^^^^^^^^^
  |         ------ the right side only runs if this is true
  |
  = hint: do it in a statement of its own before this one, or inside an `if`
",
    );
}

#[test]
fn a_measured_left_side_evaluates_the_right_side() {
    refused("if (r == 1 && 1 / 0 == 0) { }", "Division by zero");
    refused("if (r == 1 || 1 / 0 == 0) { }", "Division by zero");
    refused(
        "let z: int = 0; let v: bool = r == 0 && 1 / z == 0;",
        "Division by zero",
    );
    // What is assigned there may keep its old value.
    refused(
        "let mut v: bool = false; let w: bool = r == 1 && (v = true); if (v) { X(b); }",
        "can only test one measured bit",
    );
    // With a known left side it is certain.
    assert_eq!(
        measured("let mut v: bool = false; let w: bool = true && (v = true); if (v) { X(b); }"),
        "x q[1];"
    );
    assert_eq!(
        measured("let mut v: bool = false; let w: bool = false && (v = true); if (v) { X(b); }"),
        ""
    );
    // The same value on both paths is still known.
    assert_eq!(
        measured("let mut v: bool = true; let w: bool = r == 1 && (v = true); if (v) { X(b); }"),
        "x q[1];"
    );
}

#[test]
fn a_condition_on_one_measured_bit_becomes_one_test() {
    let one = "if (c[0] == true) { x q[1]; }";
    let zero = "if (c[0] == false) { x q[1]; }";
    for (condition, expected) in [
        ("n < 2 && r == 1", one),
        ("r == 1 && n < 2", one),
        ("n > 2 || r == 1", one),
        ("r == 1 || n > 2", one),
        ("r == 1 && r != 0", one),
        ("!(r == 1 || n > 2)", zero),
        ("n < 2 && n > 0 && r == 0", zero),
        // Decided at compile time.
        ("n > 2 && r == 1", ""),
        ("r == 1 && n > 2", ""),
        ("n < 2 || r == 1", "x q[1];"),
        ("r == 1 || n < 2", "x q[1];"),
        ("r == 0 && r == 1", ""),
        ("r == 0 || r == 1", "x q[1];"),
    ] {
        let got = measured(&format!("let n: int = 1; if ({}) {{ X(b); }}", condition));
        assert_eq!(got, expected, "{}", condition);
    }
    assert_eq!(
        measured("let n: int = 1; if (n < 2 && r == 1) { X(b); } else { Z(b); }"),
        "if (c[0] == true) { x q[1]; } else { z q[1]; }"
    );
}

#[test]
fn two_measured_bits_need_two_ifs() {
    let start = "let s: cbit = measure(b);";
    for op in ["&&", "||"] {
        refused(
            &format!("{start} if (r == 1 {op} s == 1) {{ X(c); }}"),
            "can only test one measured bit against 0 or 1",
        );
        // Without a gate it only affects classical values, which gets a warning as for `&`.
        let source = main_with(&format!(
            "qubit a = |0>; qubit b = |0>; H(a); H(b); let r: cbit = measure(a); let s: cbit = measure(b);
             let mut n: int = 0; let both: bool = r == 1 {op} s == 1; if (both) {{ n = 1; }}"
        ));
        let result = Compiler::compile_with_stats(&source, false).expect("compiles");
        assert_eq!(result.warnings.len(), 1);
        assert!(result.warnings[0]
            .message
            .contains("only affects classical values"));
    }
    assert_eq!(
        measured("let s: cbit = measure(b); if (r == 1) { if (s == 1) { X(c); } }"),
        "c[1] = measure q[1]; if (c[0] == true) { if (c[1] == true) { x q[2]; } }"
    );
}

#[test]
fn loops_and_functions_take_compound_conditions() {
    assert_eq!(
        run("let mut i: int = 0; while (i < 5 && i != 2) { X(a); i += 1; }"),
        "x q[0]; x q[0];"
    );
    assert_eq!(
        run("for i in range(0, 4) { if (i == 0 || i > 1 && i < 3) { X(a); } }"),
        "x q[0]; x q[0];"
    );
    assert_eq!(
        run("qreg q[3] = |000>; let mut i: int = 0; while (i < 3 && 6 / (3 - i) > 1) { X(q[i]); i += 1; }"),
        "x q[3]; x q[4]; x q[5];"
    );
    // A measured bit cannot decide how often a loop with gates runs.
    refused(
        "let mut i: int = 0; while (i < 3 && r == 1) { X(b); i += 1; }",
        "not supported by the OpenQASM 3 backend",
    );
    let result = Compiler::compile_with_stats(
        "fn both(a: bool, b: bool, inout q: qubit)
             given 0, a = true, b = true expect |1>
             given 0, a = true, b = false expect |0>
             given 0, a = false, b = true expect |0>
         {
             if (a && b) { X(q); }
         }
         fn either(n: int, inout q: qubit)
             given 0, n = 0 expect |1>
             given 0, n = 5 expect |0>
             given 0, n = 10 expect |1>
         {
             if (n == 0 || 10 / n < 2) { X(q); }
         }
         fn main() -> int { return 0; }",
        false,
    );
    assert_eq!(result.expect("compiles").promises.kept, 6);
}

#[test]
fn a_value_in_a_promise_stays_a_plain_value() {
    for op in ["&&", "||", "&"] {
        let source = format!(
            "fn f(on: bool, inout q: qubit) given 0, on = true {op} true expect |1> {{ X(q); }}
             fn main() -> int {{ return 0; }}"
        );
        err(
            &source,
            &format!("Expected `expect` after the input, found '{op}'"),
        );
    }
}

/// The message and the hint for `let v: bool = <expr>;`, with variables of every type.
fn type_errors(expr: &str) -> Vec<(String, String)> {
    let source = format!(
        "struct Pair {{ bit: cbit, n: int }};
         fn nothing() {{ }}
         fn main() -> int {{
             qubit q = |0>; qreg reg[2] = |00>; qubit other = |0>;
             cbit c; cbit bits[2]; let p: Pair = Pair {{ bit: 0, n: 1 }};
             let n: int = 1; let x: float = 0.5; let s: string = \"a\"; let ok: bool = true;
             let v: bool = {};
             return 0;
         }}",
        expr
    );
    let errors = Compiler::build(&source, false).expect_err(expr);
    let text = |e: &Diagnostic| (e.message.clone(), e.hint.clone().unwrap_or_default());
    errors.iter().map(text).collect()
}

#[test]
fn only_bool_is_accepted() {
    let bit = |name: &str| format!("A measured bit is not a bool. Write `{} == 1`", name);
    let number = |name: &str| format!("Compare the number, as in `{} != 0`", name);
    let other = "Use a comparison, or a variable of type bool".to_string();
    let measure = |name: &str| {
        format!("Measure the qubit and compare the result, as in `measure({name}) == 1`")
    };
    for (value, ty, hint) in [
        ("c", "cbit", bit("c")),
        ("bits[1]", "cbit", bit("bits[1]")),
        ("p.bit", "cbit", bit("p.bit")),
        ("measure(q)", "cbit", bit("measure(q)")),
        ("measure(reg[0])", "cbit", bit("measure(reg[0])")),
        // Too long to repeat.
        ("bits[n + 0]", "cbit", bit("c")),
        // Not a measured bit, so the hint does not speak of one.
        ("n", "int", number("n")),
        ("p.n", "int", number("p.n")),
        ("1", "int", number("1")),
        ("x", "float", number("x")),
        ("(n + 1)", "int", number("x")),
        ("q", "qubit", measure("q")),
        ("reg[1]", "qubit", measure("reg[1]")),
        ("reg", "qreg[2]", other.clone()),
        ("s", "string", other.clone()),
        ("(true, 1)", "(bool, int)", other.clone()),
        ("p", "Pair", other.clone()),
        ("nothing()", "()", other.clone()),
    ] {
        for op in ["&&", "||"] {
            let message = |side| format!("The {side} side of `{op}` must be bool, found {ty}");
            let left = (message("left"), hint.clone());
            let right = (message("right"), hint.clone());
            let expr = format!("{value} {op} ok");
            assert_eq!(type_errors(&expr), from_ref(&left), "{}", expr);
            // Also behind a left side that decides alone.
            for first in ["true", "false", "ok"] {
                let expr = format!("{first} {op} {value}");
                assert_eq!(type_errors(&expr), from_ref(&right), "{}", expr);
            }
            // Each side gets its own error, in the order of the source.
            if !value.contains("measure") {
                let expr = format!("{value} {op} {value}");
                assert_eq!(type_errors(&expr), [left, right], "{}", expr);
            }
        }
    }
    // Two sides that would be fine for `==`.
    assert_eq!(type_errors("c && n").len(), 2);
    assert_eq!(
        type_errors("false && missing")[0].0,
        "Variable 'missing' not found"
    );
    assert_eq!(
        type_errors("(ok && ok) + 1")[0].0,
        "Cannot apply `+` to types bool and int"
    );
}

#[test]
fn the_type_error_points_at_the_wrong_side() {
    shows(
        "fn main() -> int {
    qubit q = |0>;
    let r: cbit = measure(q);
    let n: int = 2;
    if (n > 1 && r) { }
    return 0;
}
",
        "error[semantic]: the right side of `&&` must be bool, found cbit
 --> x.qc:5:18
  |
5 |     if (n > 1 && r) { }
  |                  ^
  |
  = hint: a measured bit is not a bool. Write `r == 1`
",
    );
}

#[test]
fn there_is_no_compound_assignment() {
    for op in ["&&", "||"] {
        for source in [format!("ok {op}= false;"), format!("ok {op} = false;")] {
            let source = main_with(&format!("let mut ok: bool = true; {source}"));
            let errors = err(&source, &format!("QCLang has no `{op}=`"));
            assert_eq!(errors.len(), 1, "{:?}", errors);
            let hint = format!("rite the variable on both sides, as in `a = a {op} b`");
            assert!(errors[0].contains(&hint), "{}", errors[0]);
        }
    }
    // The way to write it.
    assert_eq!(
        run("let mut ok: bool = true; ok = ok && false; if (ok) { X(a); }"),
        ""
    );
}

#[test]
fn a_missing_side_is_an_error() {
    for value in [
        "true &&",
        "&& true",
        "true && && true",
        "true ||",
        "|| true",
        "true & & true",
        "true | | true",
    ] {
        err(
            &main_with(&format!("let v: bool = {};", value)),
            "Expected expression, found",
        );
    }
}

#[test]
fn long_chains_and_deep_nesting_work() {
    let chain = |n: usize, op: &str, last: &str| {
        let left = format!("true {op} ").repeat(n);
        main_with(&format!("qubit a = |0>; if ({left}{last}) {{ X(a); }}"))
    };
    let nested = format!("{}true{}", "(true && ".repeat(190), ")".repeat(190));
    let nested = main_with(&format!("qubit a = |0>; if ({nested}) {{ X(a); }}"));
    let check = move || {
        for source in [
            chain(1000, "&&", "true"),
            chain(1000, "||", "false"),
            nested,
        ] {
            assert_eq!(body(&ok(&source)), ["x q[0];"]);
        }
        err(&chain(1001, "&&", "true"), "more than 1000 operators");
    };
    // The stack of the command line.
    let thread = std::thread::Builder::new().stack_size(64 << 20);
    thread.spawn(check).unwrap().join().expect("no crash");
}

/// A random condition on constants and the measured bit `r`, and its value for both results.
fn condition(random: &mut impl FnMut(usize) -> usize, depth: usize) -> (String, [bool; 2]) {
    if depth == 0 || random(4) == 0 {
        return match random(4) {
            0 => ("true".to_string(), [true, true]),
            1 => ("n > 2".to_string(), [false, false]),
            2 => ("r == 1".to_string(), [false, true]),
            _ => ("r == 0".to_string(), [true, false]),
        };
    }
    let (a, x) = condition(random, depth - 1);
    let (b, y) = condition(random, depth - 1);
    match random(5) {
        0 => (format!("!({a})"), x.map(|x| !x)),
        1 | 2 => (format!("({a}) && ({b})"), [x[0] && y[0], x[1] && y[1]]),
        _ => (format!("({a}) || ({b})"), [x[0] || y[0], x[1] || y[1]]),
    }
}

#[test]
fn random_conditions_agree_with_a_truth_table() {
    let mut state = 7u64;
    let mut random = |n: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 33) as usize % n
    };
    let mut seen = std::collections::HashSet::new();
    for _ in 0..400 {
        let (text, [zero, one]) = condition(&mut random, 4);
        let expected = match (zero, one) {
            (false, false) => "",
            (true, true) => "x q[1];",
            (false, true) => "if (c[0] == true) { x q[1]; }",
            (true, false) => "if (c[0] == false) { x q[1]; }",
        };
        let got = measured(&format!("let n: int = 1; if ({text}) {{ X(b); }}"));
        assert_eq!(got, expected, "{}", text);
        seen.insert(expected);
        // Without anything that could go wrong on the right side, `&` and `|` mean the same.
        let eager = text.replace("&&", "&").replace("||", "|");
        let got = measured(&format!("let n: int = 1; if ({eager}) {{ X(b); }}"));
        assert_eq!(got, expected, "{}", eager);
    }
    assert_eq!(seen.len(), 4);
}
