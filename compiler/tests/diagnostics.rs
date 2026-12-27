//! What the user sees for typical mistakes, word for word.
use qclang_compiler::Compiler;

/// The errors of a program as `qclang` prints them, without colours.
#[track_caller]
fn shows(source: &str, expected: &str) {
    let errors = match Compiler::build(source, false) {
        Ok(_) => panic!("accepted:\n{}", source),
        Err(errors) => errors,
    };
    let text: Vec<String> = errors.iter().map(|e| e.render(source, "x.qc")).collect();
    let text = anstream::adapter::strip_str(&text.join("\n")).to_string();
    assert_eq!(text, expected, "\n{}", text);
}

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
