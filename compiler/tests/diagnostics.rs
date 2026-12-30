//! What the user sees for typical mistakes, word for word.
mod common;
use common::shows;
use qclang_compiler::Compiler;

#[test]
fn the_example_in_the_readmes_is_real() {
    for readme in [
        include_str!("../../README.md"),
        include_str!("../../python/README.md"),
    ] {
        let readme = readme.replace("\r\n", "\n");
        let block = |start: &str| {
            let (_, rest) = readme.split_once(start).expect("a block in the README");
            rest.split_once("```").expect("the end of the block").0
        };
        let shown = block("```text\n").replace("bell.qc", "x.qc");
        shows(block("```rust\n"), &shown);
    }
}

#[test]
fn a_safety_error_shows_both_places() {
    shows(
        r#"fn main() -> int {
    qreg q[2] = |00>;
    H(q[0]);
    cbit a = measure(q[0]);
    CNOT(q[0], q[1]);
    return 0;
}
"#,
        r#"error[ownership]: qubit 'q[0]' used after measurement
 --> x.qc:5:10
  |
4 |     cbit a = measure(q[0]);
  |                      ---- measured here
5 |     CNOT(q[0], q[1]);
  |          ^^^^
  |
  = hint: measurement consumes the qubit. Do this before measuring, or use a new qubit
"#,
    );
}

#[test]
fn a_missing_semicolon_is_shown_where_it_belongs() {
    shows(
        r#"fn main() -> int {
    qubit q = |0>;
    H(q)
    cbit c = measure(q);
    return 0;
}
"#,
        r#"error[syntax]: expected ';' after expression, found 'cbit'
 --> x.qc:3:9
  |
3 |     H(q)
  |         ^
  |
  = hint: add ';' here
"#,
    );
}

#[test]
fn missing_type_hint_shows_example() {
    shows(
        r#"fn main() -> int {
    qubit a = |0>;
    let r = measure(a);
    return 0;
}
"#,
        r#"error[syntax]: expected ':' after variable name, found '='
 --> x.qc:3:11
  |
3 |     let r = measure(a);
  |           ^
  |
  = hint: write the type, as in `let r: cbit = measure(q);`
"#,
    );
}

#[test]
fn a_loop_condition_that_measures_shows_the_condition() {
    shows(
        r#"fn main() -> int {
    qreg q[3] = |111>;
    let mut i: int = 0;
    while (measure(q[i]) == 1) { i += 1; }
    return 0;
}
"#,
        r#"error[circuit]: quantum operations in the condition of a loop that a measurement controls are not supported by the OpenQASM 3 backend
 --> x.qc:4:12
  |
4 |     while (measure(q[i]) == 1) { i += 1; }
  |            ^^^^^^^^^^^^^^^^^^
  |
  = hint: use a `for` loop with a fixed range and an `if` on the result inside it
"#,
    );
}

#[test]
fn a_variable_that_a_measured_loop_changes_shows_the_if() {
    shows(
        r#"fn main() -> int {
    qubit a = |0>;
    qubit t = |0>;
    H(a);
    let r: cbit = measure(a);
    let mut v: bool = false;
    while (r == 1) { if (v = true) { } }
    if (v) { X(t); }
    return 0;
}
"#,
        r#"error[circuit]: an `if` with quantum operations can only test one measured bit against 0 or 1
 --> x.qc:8:5
  |
8 |     if (v) { X(t); }
  |     ^^^^^^^^^^^^^^^^
  |
  = hint: to test several bits, put one `if` inside another. If a variable changed in a loop or branch that a measurement controls, test the measured bit instead
"#,
    );
}

#[test]
fn range_dots_hint_shows_range_call() {
    shows(
        r#"fn main() -> int {
    qubit a = |0>;
    for i in 0..3 { X(a); }
    return 0;
}
"#,
        r#"error[syntax]: expected 'range', found 'float 0'
 --> x.qc:3:14
  |
3 |     for i in 0..3 { X(a); }
  |              ^^
  |
  = hint: write `range(start, end)`, as in `range(0, 3)`
"#,
    );
}

#[test]
fn qfor_range_dots_hint_shows_range_call() {
    shows(
        r#"fn main() -> int {
    qubit a = |0>;
    qfor i in 0..3 { X(a); }
    return 0;
}
"#,
        r#"error[syntax]: expected 'range', found 'float 0'
 --> x.qc:3:15
  |
3 |     qfor i in 0..3 { X(a); }
  |               ^^
  |
  = hint: write `range(start, end)`, as in `range(0, 3)`
"#,
    );
}

#[test]
fn an_error_inside_a_function_also_shows_the_call() {
    shows(
        r#"fn turn(q: qubit, n: int) -> qubit {
    RX(1.0 / (n - 1), q);
    int bad = 6 / (n - 1);
    return q;
}

fn main() -> int {
    qubit q = |0>;
    qubit r = turn(q, 1);
    return 0;
}
"#,
        r#"error[circuit]: rotation angle is not a finite number
 --> x.qc:2:8
  |
2 |     RX(1.0 / (n - 1), q);
  |        ^^^^^^^^^^^^^
...
9 |     qubit r = turn(q, 1);
  |               ---------- in this call of 'turn'
  |
  = hint: check the calculation for a division by zero or an overflow
"#,
    );
}

#[test]
fn a_misspelled_name_gets_a_suggestion() {
    shows(
        r#"fn main() -> int {
    qubit alice = |0>;
    H(alcie);
    return 0;
}
"#,
        r#"error[semantic]: variable 'alcie' not found
 --> x.qc:3:7
  |
3 |     H(alcie);
  |       ^^^^^
  |
  = hint: did you mean 'alice'?
"#,
    );
}

#[test]
fn a_missing_gate_shows_its_replacement() {
    shows(
        r#"fn main() -> int {
    qreg q[3] = |000>;
    CSX(q[0], q[1]);
    return 0;
}
"#,
        r#"error[semantic]: function 'CSX' not found
 --> x.qc:3:5
  |
3 |     CSX(q[0], q[1]);
  |     ^^^^^^^^^^^^^^^
  |
  = hint: QCLang has no CSX gate yet. Write `H(b); CP(1.5707963267948966, a, b); H(b);`
"#,
    );
}

#[test]
fn a_gate_of_the_library_is_a_hint_and_not_a_missing_gate() {
    shows(
        r#"fn main() -> int {
    qreg q[3] = |000>;
    CCZ(q[0], q[1], q[2]);
    return 0;
}
"#,
        r#"error[semantic]: function 'CCZ' not found
 --> x.qc:3:5
  |
3 |     CCZ(q[0], q[1], q[2]);
  |     ^^^^^^^^^^^^^^^^^^^^^
  |
  = hint: it is a function of the library. Add `import std::gates;` at the top, and write `gates::ccz(a, b, c);`
"#,
    );
    // With the import, only the name is missing.
    for (import, name) in [
        ("std::gates", "gates::ccz"),
        ("std::gates as more", "more::ccz"),
    ] {
        let src = format!(
            "import {import}; fn main() -> int {{ qreg q[3] = |000>; ccz(q[0], q[1], q[2]); return 0; }}"
        );
        let error = Compiler::compile_with_stats(&src, false)
            .unwrap_err()
            .concat();
        let hint = format!("Did you mean '{name}'?");
        assert!(error.contains(&hint), "{error}");
        let right = src.replace("ccz(q", &format!("{name}(q"));
        assert!(
            Compiler::compile_with_stats(&right, false).is_ok(),
            "{right}"
        );
    }
}

/// The error of a program that calls `name`, which is neither a gate nor a function.
fn hint_for(name: &str) -> String {
    let src = format!(
        "fn main() -> int {{ qreg q[3] = |000>; {}(q[0], q[1], q[2]); return 0; }}",
        name
    );
    let errors = Compiler::compile_with_stats(&src, false).unwrap_err();
    assert_eq!(errors.len(), 1, "{:?}", errors);
    errors[0].clone()
}

/// Every replacement is the gate that it stands for: compared with the gate built in another way.
#[test]
fn the_replacements_for_missing_gates_are_right() {
    for (name, qubits, same) in [
        ("SXdg", "q", "H(q); Sdg(q); H(q);"),
        ("CS", "a, b", "T(a); T(b); CNOT(a, b); Tdg(b); CNOT(a, b);"),
        (
            "CSdg",
            "a, b",
            "Tdg(a); Tdg(b); CNOT(a, b); T(b); CNOT(a, b);",
        ),
        (
            "CSX",
            "a, b",
            "H(b); T(a); T(b); CNOT(a, b); Tdg(b); CNOT(a, b); H(b);",
        ),
    ] {
        let error = hint_for(name);
        let start = format!("QCLang has no {} gate yet. Write `", name);
        let gates = error.split(&start).nth(1).expect(&error);
        let gates = gates.split('`').next().unwrap();
        let params = qubits.replace(", ", ": qubit, ") + ": qubit";
        let (returns, value) = match qubits.matches(',').count() {
            0 => ("qubit".to_string(), qubits.to_string()),
            n => (
                format!("(qubit{})", ", qubit".repeat(n)),
                format!("({})", qubits),
            ),
        };
        let src = format!(
            "fn other({params}) -> {returns} {{ {same} return {value}; }}
             fn hint({params}) -> {returns} given any expect exactly same as other {{ {gates} return {value}; }}
             fn main() -> int {{ return 0; }}"
        );
        Compiler::compile_with_stats(&src, false)
            .unwrap_or_else(|e| panic!("{}: {}", name, e.join("\n")));
    }
    for name in ["CU", "RXX", "RZZ", "iSWAP"] {
        let error = hint_for(name);
        let text = format!("QCLang has no {} gate yet", name);
        assert!(error.trim_end().ends_with(&text), "{}", error);
    }
}

#[test]
fn the_replacement_for_u2_is_right() {
    let gate = "U(1.5707963267948966, phi, lambda, q);";
    for name in ["U2", "u2"] {
        let error = hint_for(name);
        let hint = format!("QCLang has no {name} gate yet. Write `{gate}`");
        assert!(error.trim_end().ends_with(&hint), "{}", error);
    }
    // From its definition: a phase, a quarter turn around y, and another phase.
    let gate = gate.replace("phi", "0.4").replace("lambda", "-2.3");
    let src = format!(
        "fn other(inout q: qubit) {{ P(-2.3, q); Z(q); H(q); P(0.4, q); }}
         fn hint(inout q: qubit) given any expect exactly same as other {{ {gate} }}
         fn main() -> int {{ return 0; }}"
    );
    Compiler::compile_with_stats(&src, false).unwrap_or_else(|e| panic!("{}", e.join("\n")));
}

#[test]
fn names_from_other_tools_lead_to_the_gate() {
    for (name, gate) in [
        ("CX", "CNOT"),
        ("cx", "CNOT"),
        ("Toffoli", "CCX"),
        ("CCNOT", "CCX"),
        ("Fredkin", "CSWAP"),
        ("U1", "P"),
        ("U3", "U"),
        ("u3", "U"),
        ("Phase", "P"),
        ("CU1", "CP"),
        ("CPhase", "CP"),
    ] {
        let error = hint_for(name);
        assert!(
            error.contains(&format!("Did you mean '{}'?", gate)),
            "{}",
            error
        );
    }
}

/// Regression: a gate that exists must never be called missing.
#[test]
fn no_hint_says_that_a_supported_gate_is_missing() {
    for call in [
        "CZ(a, b)",
        "Sdg(a)",
        "Tdg(a)",
        "CCX(a, b, c)",
        "cz(a, b)",
        "sdg(a)",
        "TDG(a)",
        "ccx(a, b, c)",
        "U(0.1, 0.2, 0.3, a)",
        "u(0.1, 0.2, 0.3, a)",
    ] {
        let src = format!(
            "fn main() -> int {{ qubit a = |0>; qubit b = |0>; qubit c = |0>; {}; return 0; }}",
            call
        );
        assert!(
            Compiler::compile_with_stats(&src, false).is_ok(),
            "{}",
            call
        );
    }
    let errors = Compiler::compile_with_stats(
        "fn main() -> int { qubit a = |0>; CCX(a); return 0; }",
        false,
    )
    .unwrap_err();
    assert!(
        errors[0].contains("Gate CCX expects 3 qubit arguments, got 1")
            && errors[0].contains("Write `CCX(a, b, c);`"),
        "{}",
        errors[0]
    );
}

#[test]
fn misspelled_cnot_still_gets_a_suggestion() {
    shows(
        r#"fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    CNTO(a, b);
    return 0;
}
"#,
        r#"error[semantic]: function 'CNTO' not found
 --> x.qc:4:5
  |
4 |     CNTO(a, b);
  |     ^^^^^^^^^^
  |
  = hint: did you mean 'CNOT'?
"#,
    );
}

#[test]
fn a_broken_promise_shows_expected_and_actual() {
    shows(
        r#"fn bell(a: qubit, b: qubit)
    given 00 expect 00: 50%, 11: 50%
{
    H(a);
}

fn main() -> int { return 0; }
"#,
        r#"error[promise]: 'bell' does not do what it promises
 --> x.qc:2:5
  |
2 |     given 00 expect 00: 50%, 11: 50%
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  |
  = given:    00
  = expected: 00: 50%, 11: 50%
  = actual:   00: 50%, 10: 50%
  = hint:     look for a missing, extra or swapped gate in the function, or correct the promise
"#,
    );
}
