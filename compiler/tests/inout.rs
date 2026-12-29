//! `inout` parameters: the caller keeps its qubits, the function has to give them back, and no
//! qubit is passed twice.
mod common;
use common::statevector::{distributions_equal, run, states_equal};
use common::{body, compile, compile_opt, err, main_with, ok, shows};
use qclang_compiler::Compiler;

const MAIN: &str = "fn main() -> int { return 0; }\n";

/// Functions that `main` never calls.
fn alone(functions: &str) -> String {
    format!("{functions}\n{MAIN}")
}

/// Each promise of the functions is checked and kept.
#[track_caller]
fn kept(functions: &str, promises: usize) {
    match Compiler::compile_with_stats(&alone(functions), false) {
        Ok(res) => {
            assert_eq!((res.promises.kept, res.promises.unchecked), (promises, 0));
            assert!(res.warnings.is_empty(), "{:?}", res.warnings);
        }
        Err(errors) => panic!("{}\n{}", functions, errors.join("\n")),
    }
}

// ------------------------------------------------------------- the qubit survives

#[test]
fn measuring_an_inout_qubit_shows_both_places() {
    shows(
        &alone(
            "fn read(inout q: qubit) -> cbit {
    H(q);
    return measure(q);
}",
        ),
        "error[ownership]: `inout` qubit 'q' is measured, so the caller cannot get it back
 --> x.qc:3:20
  |
1 | fn read(inout q: qubit) -> cbit {
  |         -------------- given back when 'read' ends
...
3 |     return measure(q);
  |                    ^
  |
  = hint: measure a helper qubit instead, or remove `inout` if 'read' uses up the qubit
",
    );
}

#[test]
fn measuring_in_one_branch_is_an_error() {
    shows(
        &alone(
            "fn read(inout q: qubit, now: bool) {
    H(q);
    if (now) {
        cbit r = measure(q);
    }
}",
        ),
        "error[ownership]: `inout` qubit 'q' is measured on one path, so the caller cannot get it back
 --> x.qc:4:26
  |
1 | fn read(inout q: qubit, now: bool) {
  |         -------------- given back when 'read' ends
...
4 |         cbit r = measure(q);
  |                          ^
  |
  = hint: measure a helper qubit instead, or remove `inout` if 'read' uses up the qubit
",
    );
}

#[test]
fn measuring_an_element_is_an_error() {
    shows(
        &alone(
            "fn read(inout r: qreg[3]) -> cbit {
    return measure(r[1]);
}",
        ),
        "error[ownership]: `inout` qubit 'r[1]' is measured, so the caller cannot get it back
 --> x.qc:2:20
  |
1 | fn read(inout r: qreg[3]) -> cbit {
  |         ---------------- given back when 'read' ends
2 |     return measure(r[1]);
  |                    ^^^^
  |
  = hint: measure a helper qubit instead, or remove `inout` if 'read' uses up the qubit
",
    );
}

#[test]
fn moving_an_inout_qubit_is_an_error() {
    shows(
        &alone(
            "fn f(inout q: qubit) {
    let b: qubit = q;
    H(b);
}",
        ),
        "error[ownership]: `inout` qubit 'q' is moved, so the caller cannot get it back
 --> x.qc:2:20
  |
1 | fn f(inout q: qubit) {
  |      -------------- given back when 'f' ends
2 |     let b: qubit = q;
  |                    ^
  |
  = hint: use 'q' itself
",
    );
}

#[test]
fn a_function_that_uses_up_the_qubit_is_an_error() {
    shows(
        &alone(
            "fn take(q: qubit) -> cbit { return measure(q); }
fn f(inout q: qubit) -> cbit {
    return take(q);
}",
        ),
        "error[ownership]: `inout` qubit 'q' is moved into 'take', so the caller cannot get it back
 --> x.qc:3:17
  |
2 | fn f(inout q: qubit) -> cbit {
  |      -------------- given back when 'f' ends
3 |     return take(q);
  |                 ^
  |
  = hint: if 'take' gives the qubit back, make its parameter `inout` too
",
    );
}

#[test]
fn returning_an_inout_qubit_is_an_error() {
    shows(
        &alone(
            "fn f(inout q: qubit) -> qubit {
    H(q);
    return q;
}",
        ),
        "error[ownership]: `inout` qubit 'q' is returned, but it goes back to the caller anyway
 --> x.qc:3:12
  |
1 | fn f(inout q: qubit) -> qubit {
  |      -------------- given back when 'f' ends
...
3 |     return q;
  |            ^
  |
  = hint: leave 'q' out of the `return`
",
    );
}

/// `f(q, r, n)` with this body, where `take` uses up its qubits.
fn in_function(body: &str) -> String {
    alone(&format!(
        "fn take(q: qubit) -> cbit {{ return measure(q); }}
         fn pair(q: qreg[2]) -> cbit {{ return measure(q[0]); }}
         fn f(inout q: qubit, inout r: qreg[2], n: int) -> int {{ {body} }}"
    ))
}

#[test]
fn every_way_to_lose_a_qubit_is_found_once() {
    let on = |path: &str| format!("is measured{path}, so the caller cannot get it back");
    for (body, what, how) in [
        ("cbit c = measure(q); return 0;", "qubit 'q'", on("")),
        ("cbit c = measure(H(q)); return 0;", "qubit 'q'", on("")),
        ("let b: bool = measure(q) == 1; return 0;", "qubit 'q'", on("")),
        ("if (n == 0) { cbit c = measure(q); } else { cbit d = measure(q); } return 0;", "qubit 'q'", on("")),
        ("cbit c = measure(q); if (n == 0) { return 1; } return 0;", "qubit 'q'", on("")),
        ("if (n == 0) { cbit c = measure(q); return 1; } return 0;", "qubit 'q'", on(" on one path")),
        ("if (n == 0) { H(q); } else { cbit c = measure(q); } return 0;", "qubit 'q'", on(" on one path")),
        ("for i in range(0, n) { cbit c = measure(q); } return 0;", "qubit 'q'", on("")),
        // Only the `break` leads out of the loop with the qubit measured.
        ("for i in range(0, n) { if (i == 1) { cbit c = measure(q); break; } return 1; } return 0;", "qubit 'q'", on(" on one path")),
        ("for i in range(0, 2) { cbit c = measure(r[i]); } return 0;", "qubit 'r[i]'", on("")),
        ("cbit c = measure(r[n - 1]); return 0;", "qubit 'r[n - 1]'", on("")),
        ("cbit c = measure(r[n * 2 - 1]); return 0;", "qubit 'r[...]'", on("")),
        ("let b: qreg[2] = r; return 0;", "register 'r'", "is moved, so".into()),
        ("cbit c = pair(r); return 0;", "register 'r'", "is moved into 'pair', so".into()),
        ("if (n == 0) { cbit c = take(r[0]); } return 0;", "qubit 'r[0]'", "is moved into 'take' on one path, so".into()),
        ("CNOT(H(q), r[0]); return 0;", "qubit 'q'", "is moved, so".into()),
        ("let t: (qubit, int) = (q, 1); return 0;", "qubit 'q'", "is moved, so".into()),
    ] {
        let errors = err(&in_function(body), &format!("`inout` {what} {how}"));
        assert_eq!(errors.len(), 1, "{body}\n{}", errors.join("\n"));
    }
    let each = err(
        &in_function("cbit c = measure(r[0]); cbit d = measure(r[1]); return 0;"),
        "'r[1]'",
    );
    assert_eq!(each.len(), 2, "{}", each.join("\n"));
    err(
        &in_function("CNOT(H(q), r[0]); return 0;"),
        "Apply the gate in a statement of its own, and then use 'q' itself",
    );
    // An index that is only known after unrolling is found without a call of the function.
    err(
        &alone("fn f(inout r: qreg[2]) -> qubit { let i: int = 1; return r[i]; }"),
        "`inout` qubit 'r[i]' is returned, but it goes back to the caller anyway",
    );
}

#[test]
fn a_function_that_keeps_its_qubits_is_fine() {
    for body in [
        "return 0;",
        "H(q); H(r); CNOT(q, r[n]); return 0;",
        "for i in range(0, n) { H(q); H(r[i]); } return 0;",
        "if (n == 0) { X(q); return 1; } H(q); return 0;",
        "qubit h = |0>; CNOT(q, h); if (measure(h) == 1) { X(q); } return 0;",
        "f0(q, r); f0(r[0], r2(n)); return 0;",
    ] {
        let body = body.replace("f0(r[0], r2(n));", "");
        ok(&alone(&format!(
            "fn f0(inout a: qubit, inout b: qreg[2]) {{ CNOT(a, b[1]); }}
             fn f(inout q: qubit, inout r: qreg[2], n: int) -> int {{ {body} }}"
        )));
    }
}

// ------------------------------------------------------------ no qubit twice

#[test]
fn a_register_and_its_element_cannot_go_into_one_call() {
    let program = |call: &str, params: &str| {
        format!("fn foo({params}) {{ CNOT(a, b[1]); }}\nfn main() -> int {{\n    qreg q[2] = |00>;\n    {call}\n    return 0;\n}}\n")
    };
    shows(
        &program("foo(q[0], q);", "inout a: qubit, inout b: qreg[2]"),
        "error[ownership]: qubit 'q[0]' is passed more than once to function 'foo'
 --> x.qc:4:15
  |
4 |     foo(q[0], q);
  |               ^
  |         ---- first passed here
  |
  = hint: an `inout` argument needs qubits of its own, and the register 'q' contains 'q[0]'
",
    );
    shows(
        &program("foo(q, q[0]);", "inout b: qreg[2], inout a: qubit"),
        "error[ownership]: qubit 'q[0]' is passed more than once to function 'foo'
 --> x.qc:4:12
  |
4 |     foo(q, q[0]);
  |            ^^^^
  |         - first passed here
  |
  = hint: an `inout` argument needs qubits of its own, and the register 'q' contains 'q[0]'
",
    );
}

#[test]
fn a_qubit_cannot_be_measured_in_the_call_that_uses_it() {
    shows(
        "fn foo(inout a: qubit, r: cbit) { H(a); }
fn main() -> int {
    qubit a = |0>;
    foo(a, measure(a));
    return 0;
}
",
        "error[ownership]: qubit 'a' is measured while function 'foo' uses it
 --> x.qc:4:20
  |
4 |     foo(a, measure(a));
  |                    ^
  |         - passed to 'foo' here
  |
  = hint: an `inout` argument is in use during the whole call. Do this before or after the call
",
    );
}

/// A call in `main` with two qubits and a register, and with functions that take one of each.
fn call(stmts: &str) -> String {
    let functions = "struct P { a: qubit, b: qubit };
        fn two(inout a: qubit, inout b: qubit) { CNOT(a, b); }
        fn regs(inout a: qreg[3], inout b: qreg[3]) { CNOT(a[0], b[1]); }
        fn part(inout a: qubit, inout b: qreg[3]) { CNOT(b[0], a); }
        fn mixed(inout a: qubit, b: qreg[3]) { CNOT(b[0], a); }
        fn first(inout a: qubit, b: qubit) { CNOT(b, a); }
        fn last(b: qubit, inout a: qubit) { CNOT(b, a); }
        fn with(inout a: qubit, p: P) { let P2: P = p; CNOT(P2.a, a); }
        fn bit(inout a: qubit, r: cbit) { H(a); }
        fn number(r: cbit, inout a: qubit) { H(a); }
        fn take(q: qubit) -> cbit { return measure(q); }
        fn read(inout q: qubit) -> cbit { qubit h = |0>; CNOT(q, h); return measure(h); }
        fn neither(a: qubit, b: qubit) -> cbit { CNOT(a, b); return measure(b); }";
    let main = main_with(&format!(
        "qubit a = |0>; qubit b = |0>; qreg q[3] = |000>; {stmts}"
    ));
    format!("{functions}\n{main}")
}

#[test]
fn a_qubit_passed_twice_is_found_in_any_order() {
    let twice =
        |what: &str, name: &str| format!("{what} is passed more than once to function '{name}'");
    for (stmts, error) in [
        ("two(a, a);", twice("Qubit 'a'", "two")),
        ("two(q[1], q[1]);", twice("Qubit 'q[1]'", "two")),
        ("regs(q, q);", twice("Register 'q'", "regs")),
        // One of the two is enough.
        ("mixed(q[0], q);", twice("Qubit 'q[0]'", "mixed")),
        ("last(a, a);", twice("Qubit 'a'", "last")),
        ("last(H(a), a);", twice("Qubit 'a'", "last")),
        (
            "let p: P = P { a: a, b: b }; with(p.b, p);",
            twice("Qubit 'p.b'", "with"),
        ),
        ("with(a, P { a: b, b: a });", twice("Qubit 'a'", "with")),
        // Whatever `i` is, also if the loop never runs.
        (
            "for i in range(0, 0) { part(q[i], q); }",
            twice("Qubit 'q[i]'", "part"),
        ),
        (
            "for i in range(0, 0) { two(q[i], q[i]); }",
            twice("Qubit 'q[i]'", "two"),
        ),
        // Only known after unrolling.
        (
            "for i in range(0, 2) { for j in range(1, 3) { two(q[i], q[j]); } }",
            twice("Qubit 'q[1] (q3)'", "two"),
        ),
        (
            "let i: int = 2; two(q[i], q[2]);",
            twice("Qubit 'q[2] (q4)'", "two"),
        ),
        (
            "let i: int = 2; last(q[i], q[2]);",
            twice("Qubit 'q[2] (q4)'", "last"),
        ),
        (
            "let i: int = 2; last(q[2], q[i]);",
            twice("Qubit 'q[2] (q4)'", "last"),
        ),
        (
            "let i: int = 2; first(q[2], q[i]);",
            twice("Qubit 'q[2] (q4)'", "first"),
        ),
        // During the call.
        (
            "bit(a, take(a));",
            "Qubit 'a' is moved into 'take' while function 'bit' uses it".into(),
        ),
        (
            "bit(a, measure(H(a)));",
            "Qubit 'a' is measured while function 'bit' uses it".into(),
        ),
        (
            "let i: int = 0; bit(q[0], measure(q[i]));",
            "Qubit 'q[0] (q2)' is measured while function 'bit' uses it".into(),
        ),
        (
            "let i: int = 0; bit(q[0], take(q[i]));",
            "Qubit 'q[0] (q2)' is moved while function 'bit' uses it".into(),
        ),
        (
            "let i: int = 0; number(measure(q[i]), q[0]);",
            "Qubit 'q[0] (q2)' is measured while function 'number' uses it".into(),
        ),
        // Before it.
        (
            "number(measure(a), a);",
            "Qubit 'a' used after measurement".into(),
        ),
        (
            "cbit r = take(a); two(a, b);",
            "Use of moved quantum value 'a'".into(),
        ),
        (
            "let i: int = 0; cbit r = take(q[i]); two(q[0], b);",
            "Use of moved quantum value 'q[0] (q2)'".into(),
        ),
        // Without `inout`, the second argument is a moved value, as before.
        (
            "cbit r = neither(a, a);",
            "Use of moved quantum value 'a'".into(),
        ),
        (
            "let i: int = 0; cbit r = neither(q[0], q[i]);",
            "Use of moved quantum value 'q[0] (q2)'".into(),
        ),
    ] {
        let errors = err(&call(stmts), &error);
        assert_eq!(errors.len(), 1, "{stmts}\n{}", errors.join("\n"));
    }
}

#[test]
fn different_qubits_can_go_into_one_call() {
    for stmts in [
        "two(a, b); two(b, a); two(q[0], q[1]); two(q[2], a);",
        "for i in range(0, 2) { two(q[i], q[i + 1]); }",
        "for i in range(0, 3) { for j in range(0, 3) { if (i != j) { two(q[i], q[j]); } } }",
        "bit(a, measure(b)); bit(a, take(q[0])); bit(a, measure(q[1]));",
        // The arguments are worked out before the function starts.
        "bit(a, read(a)); number(read(a), a);",
        "let p: P = P { a: a, b: b }; two(p.a, p.b); with(q[0], p);",
    ] {
        ok(&call(stmts));
    }
}

// ---------------------------------------------------------- the caller keeps it

/// Both programs have the same instructions, with and without `-O`, and the same state.
#[track_caller]
fn same_circuit(with_calls: &str, pasted: &str) {
    let (calls, by_hand) = (ok(with_calls), ok(pasted));
    assert_eq!(body(&calls), body(&by_hand), "{with_calls}");
    let (fast, fast_by_hand) = (
        compile_opt(with_calls).unwrap(),
        compile_opt(pasted).unwrap(),
    );
    assert_eq!(body(&fast), body(&fast_by_hand), "{with_calls}");
}

#[test]
fn an_inout_call_is_the_function_body_on_the_qubits_of_the_caller() {
    let functions = "fn plus(inout q: qubit) { H(q); }
        fn link(inout r: qreg[3]) { for i in range(0, 2) { CNOT(r[i], r[i + 1]); } }
        fn ghz(inout r: qreg[3]) { plus(r[0]); link(r); }
        fn turn(angle: float, inout a: qubit, inout b: qubit) { RZ(angle, b); swap2(b, a); }
        fn swap2(inout a: qubit, inout b: qubit) { CNOT(a, b); CNOT(b, a); CNOT(a, b); }";
    let program = |stmts: &str| {
        format!(
            "{functions}\n{}",
            main_with(&format!("qreg q[3] = |000>; {stmts}"))
        )
    };
    let ghz = "H(q[0]); CNOT(q[0], q[1]); CNOT(q[1], q[2]);";
    let all = "for i in range(0, 3) { cbit r = measure(q[i]); }";
    let swap = "CNOT(q[1], q[2]); CNOT(q[2], q[1]); CNOT(q[1], q[2]);";
    for (calls, pasted) in [
        (
            "plus(q[0]); CNOT(q[0], q[1]);",
            "H(q[0]); CNOT(q[0], q[1]);",
        ),
        ("ghz(q);", ghz),
        ("ghz(q); ghz(q);", &format!("{ghz} {ghz}")),
        (
            "ghz(q); for i in range(0, 3) { cbit r = measure(q[i]); }",
            &format!("{ghz} {all}"),
        ),
        (
            "H(q); turn(0.5, q[2], q[1]); H(q);",
            &format!("H(q); RZ(0.5, q[1]); {swap} H(q);"),
        ),
        (
            "for i in range(0, 3) { plus(q[2 - i]); }",
            "H(q[2]); H(q[1]); H(q[0]);",
        ),
    ] {
        same_circuit(&program(calls), &program(pasted));
    }
}

#[test]
fn an_inout_call_can_stand_in_a_branch() {
    let program = |stmts: &str| {
        format!(
            "fn flip(inout q: qubit) {{ X(q); }}
             {}",
            main_with(&format!(
                "qubit a = |0>; qubit b = |0>; H(a); cbit m = measure(a); {stmts} cbit r = measure(b);"
            ))
        )
    };
    same_circuit(
        &program("if (m == 1) { flip(b); } else { flip(b); H(b); } flip(b);"),
        &program("if (m == 1) { X(b); } else { X(b); H(b); } X(b);"),
    );
    // Without `inout`, the qubit is gone after the branch.
    let old =
        program("if (m == 1) { flip(b); }").replace("inout q: qubit) {", "q: qubit) { return; ");
    err(&old, "Use of moved quantum value 'b'");
}

#[test]
fn a_struct_field_and_a_returned_value_work() {
    let program = |stmts: &str| {
        format!(
            "struct Node {{ q: qubit, id: int }};
             fn parity(inout a: qubit, inout b: qubit) -> cbit {{
                 qubit helper = |0>; CNOT(a, helper); CNOT(b, helper); return measure(helper);
             }}
             {}",
            main_with(&format!("qubit a = |0>; qubit b = |0>; H(a); {stmts}"))
        )
    };
    same_circuit(
        &program(
            "let n: Node = Node { q: a, id: 1 }; cbit p = parity(n.q, b); if (p == 1) { X(b); }
             cbit r = measure(n.q); cbit s = measure(b);",
        ),
        &program(
            "qubit h = |0>; CNOT(a, h); CNOT(b, h); cbit p = measure(h); if (p == 1) { X(b); }
             cbit r = measure(a); cbit s = measure(b);",
        ),
    );
}

/// Random programs with nested calls, against the same gates written out by hand.
#[test]
fn random_calls_keep_every_gate_on_its_qubit() {
    /// A linear congruential generator, so that every run tries the same programs.
    struct Rng(u64);
    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) as usize % n
        }
        /// `count` different names.
        fn pick(&mut self, names: &[String], count: usize) -> Vec<String> {
            let mut left = names.to_vec();
            (0..count)
                .map(|_| left.swap_remove(self.below(left.len())))
                .collect()
        }
    }
    /// Names of gates, and which qubits they act on.
    type Gates<'a> = Vec<(&'a str, Vec<usize>)>;
    const GATES: [(&str, usize); 8] = [
        ("H", 1),
        ("T", 1),
        ("SX", 1),
        ("RY(0.7)", 1),
        ("CNOT", 2),
        ("CP(0.3)", 2),
        ("SWAP", 2),
        ("CCX", 3),
    ];
    let gate = |name: &str, on: &[String]| match name.split_once('(') {
        Some((name, angle)) => format!(
            "{name}({}, {});",
            angle.trim_end_matches(')'),
            on.join(", ")
        ),
        None => format!("{name}({});", on.join(", ")),
    };

    let mut rng = Rng(7);
    let mut gates = 0;
    for _ in 0..150 {
        // Function `k` has `sizes[k]` parameters, and may call those before it. Its body is kept
        // as gates on the numbers of its parameters.
        let mut functions = String::new();
        let mut bodies: Vec<(usize, Gates)> = Vec::new();
        for k in 0..3 {
            let size = 3 + rng.below(2);
            let names: Vec<String> = (0..size).map(|i| format!("p{i}")).collect();
            let place = |name: &String| names.iter().position(|n| n == name).unwrap();
            let (mut text, mut flat) = (String::new(), Vec::new());
            for _ in 0..4 {
                if k > 0 && rng.below(3) == 0 {
                    let callee = rng.below(k);
                    let (wanted, inner) = bodies[callee].clone();
                    if wanted <= size {
                        let args = rng.pick(&names, wanted);
                        text += &format!("f{callee}({});", args.join(", "));
                        for (name, on) in inner {
                            flat.push((name, on.iter().map(|i| place(&args[*i])).collect()));
                        }
                        continue;
                    }
                }
                let (name, arity) = GATES[rng.below(GATES.len())];
                let on = rng.pick(&names, arity);
                text += &gate(name, &on);
                flat.push((name, on.iter().map(place).collect()));
            }
            let params: Vec<String> = names.iter().map(|n| format!("inout {n}: qubit")).collect();
            functions += &format!("fn f{k}({}) {{ {text} }}\n", params.join(", "));
            bodies.push((size, flat));
        }

        let qubits: Vec<String> = (0..5).map(|i| format!("q[{i}]")).collect();
        let (mut calls, mut pasted) = (String::new(), String::new());
        for _ in 0..3 {
            let k = rng.below(3);
            let args = rng.pick(&qubits, bodies[k].0);
            calls += &format!("f{k}({});", args.join(", "));
            for (name, on) in &bodies[k].1 {
                let on: Vec<String> = on.iter().map(|i| args[*i].clone()).collect();
                pasted += &gate(name, &on);
                gates += 1;
            }
        }
        let program = |stmts: &str, end: &str| {
            format!(
                "{functions}{}",
                main_with(&format!("qreg q[5] = |00000>; H(q); {stmts} {end}"))
            )
        };
        let measure = "for i in range(0, 5) { cbit r = measure(q[i]); }";
        same_circuit(&program(&calls, measure), &program(&pasted, measure));
        // `-O` changes neither the state nor the results.
        let (plain, fast) = (program(&calls, ""), program(&calls, measure));
        let state = |src: &str, compile: fn(&str) -> Result<String, Vec<String>>| {
            run(&compile(src).unwrap())
        };
        assert!(states_equal(
            &state(&plain, compile).state,
            &state(&plain, compile_opt).state
        ));
        assert!(distributions_equal(
            &state(&fast, compile).measured_distribution(),
            &state(&fast, compile_opt).measured_distribution(),
        ));
    }
    assert!(gates > 1000, "{gates}");
}

// ------------------------------------------------------------------- the syntax

#[test]
fn inout_is_only_for_qubits_and_registers() {
    for (ty, hint) in [
        (
            "int",
            "Remove `inout`, and return the new value if the caller needs it",
        ),
        ("float", "Remove `inout`"),
        ("bool", "Remove `inout`"),
        ("cbit", "Remove `inout`"),
        ("P", "Pass its qubits one by one, each with `inout`"),
        (
            "(qubit, qubit)",
            "Pass its qubits one by one, each with `inout`",
        ),
    ] {
        let program = alone(&format!(
            "struct P {{ a: qubit, n: int }};\nfn f(inout x: {ty}) {{ return; }}"
        ));
        let what = format!("`inout` is only for qubits and registers, but 'x' is of type {ty}");
        assert!(err(&program, &what)[0].contains(hint), "{ty}");
    }
    ok(&alone(
        "type Pair = qreg[2];\nfn f(inout x: Pair) { H(x); }",
    ));
}

#[test]
fn an_inout_argument_has_to_be_a_variable() {
    for argument in ["make()", "H(a)", "|0>"] {
        let program = format!(
            "fn make() -> qubit {{ qubit a = |0>; return a; }}\nfn plus(n: int, inout q: qubit) {{ H(q); }}\n{}",
            main_with(&format!("qubit a = |0>; plus(1, {argument});"))
        );
        err(
            &program,
            "Argument 2 of 'plus' ('q') is `inout`, so it has to be a variable",
        );
    }
}

#[test]
fn inout_is_still_a_name() {
    // The first word is only special in front of the name of a parameter.
    same_circuit(
        "fn flip(inout inout: qubit) { X(inout); }
         fn read(inout: qubit) -> cbit { return measure(inout); }
         fn main() -> int { qubit inout = |0>; flip(inout); cbit r = read(inout); return 0; }",
        &main_with("qubit a = |0>; X(a); cbit r = measure(a);"),
    );
    ok("struct inout { a: int };\nfn f(inout p) -> int { return p.a; }\nfn main() -> int { return 0; }");
    ok(&alone(
        "fn f(inout qubit a, inout qreg[2] b) { CNOT(a, b[0]); }",
    ));
    for params in ["inout mut q: qubit", "mut inout q: qubit"] {
        err(
            &alone(&format!("fn f({params}) {{ H(q); }}")),
            "A parameter cannot be both `mut` and `inout`",
        );
    }
}

// ---------------------------------------------------------------- the promises

#[test]
fn the_result_is_the_inout_parameters_and_then_the_returned_value() {
    kept(
        "fn f(inout a: qubit, inout b: qubit) given 10 expect |11> { CNOT(a, b); }",
        1,
    );
    kept(
        "fn f(inout a: qubit, inout b: qubit) -> cbit given 10 expect 111: 100% given 01 expect 010: 100%
         { CNOT(a, b); qubit h = |0>; CNOT(a, h); return measure(h); }",
        2,
    );
    // `b` is used up, wherever it stands.
    kept(
        "fn f(inout a: qubit, b: qubit) -> cbit given 01 expect 01: 100% given 10 expect 10: 100%
         { return measure(b); }
         fn g(b: qubit, inout a: qubit) -> cbit given 10 expect 01: 100% given 01 expect 10: 100%
         { return measure(b); }",
        4,
    );
    kept(
        "fn f(inout a: qubit) -> qubit given 1 expect |10> { qubit n = |0>; return n; }",
        1,
    );
    // A number is not a digit.
    kept(
        "fn f(inout a: qubit) -> int given 1 expect 0: 100% { X(a); return 5; }",
        1,
    );
    // Without `inout`, as before.
    kept(
        "fn f(a: qubit, b: qubit) -> cbit given 01 expect 1: 100% { return measure(b); }",
        1,
    );
    kept("fn f(a: qubit, b: qubit) given 01 expect |11> { X(a); }", 1);
    // Registers, and a value for a classical parameter.
    kept(
        "fn f(inout q: qreg[3], flip: bool)
             given 000, flip = true expect |100> + |011>
             given 000, flip = false expect |000> + |111>
             given 000, flip = false expect 000: 50%, 111: 50%
         { H(q[0]); for i in range(0, 2) { CNOT(q[i], q[i + 1]); } if (flip) { X(q[0]); } }",
        3,
    );
}

const PARITY: &str = "fn parity(inout a: qubit, inout b: qubit) -> cbit
    given 01 expect 011: 100%
    given 11 expect 110: 100%
    given any expect same as _parity_by_phase
{
    qubit helper = |0>;
    CNOT(a, helper);
    CNOT(b, helper);
    return measure(helper);
}
fn _parity_by_phase(inout a: qubit, inout b: qubit) -> cbit {
    qubit helper = |0>;
    H(helper);
    CZ(helper, a);
    CZ(helper, b);
    H(helper);
    return measure(helper);
}
// `same as` compares digits, not signatures.
fn _parity_returned(a: qubit, b: qubit) -> (qubit, qubit, cbit)
    given any expect same as parity
{
    qubit helper = |0>;
    CNOT(a, helper);
    CNOT(b, helper);
    return (a, b, measure(helper));
}";

#[test]
fn a_promise_sees_phases_next_to_a_returned_bit() {
    kept(PARITY, 4);
    // The percentages of the first two promises do not change.
    let wrong = PARITY.replacen("return", "Z(a);\n    return", 1);
    shows(
        &alone(wrong.split("// `same as`").next().unwrap()),
        "error[promise]: 'parity' does not do what it promises
 --> x.qc:4:5
  |
4 |     given any expect same as _parity_by_phase
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  |
  = given:    |00> + |11>
  = expected: |00> + |11> with bit 0
  = actual:   |00> - |11> with bit 0
  = hint:     the percentages are right, but not the phases between the terms
",
    );
}

#[test]
fn a_promise_that_cannot_fit_says_why() {
    for (promise, message, hint) in [
        (
            "given 01 expect |011>",
            "'f' returns measurement results, which have no state",
            "Use percentages",
        ),
        (
            "given 01 expect 1: 100%",
            "'1' has 1 digit, but the result of 'f' has (qubit, qubit, bit)",
            "first the `inout` parameters, then the returned value",
        ),
        (
            "given any expect same as input",
            "'f' takes 2 qubits but results in (qubit, qubit, bit)",
            "one output for each input",
        ),
        (
            "given 01 expect exactly same as input",
            "`exactly` is about functions that can be used inside a controlled gate",
            "Leave out `exactly`",
        ),
    ] {
        let program = alone(&format!(
            "fn f(inout a: qubit, inout b: qubit) -> cbit {promise} {{ qubit h = |0>; CNOT(a, h); return measure(h); }}"
        ));
        assert!(err(&program, message)[0].contains(hint), "{promise}");
    }
}

#[test]
fn inout_functions_can_be_compared_exactly() {
    kept(
        "fn f(inout q: qubit) given any expect exactly same as input { H(q); H(q); }",
        1,
    );
    kept(
        "fn f(inout q: qubit) given any expect exactly same as g { S(q); S(q); }
         fn g(q: qubit) -> qubit { Z(q); return q; }",
        1,
    );
    let global_phase =
        "fn f(inout q: qubit) given any expect exactly same as input { Z(q); X(q); Z(q); X(q); }";
    err(&alone(global_phase), "'f' does not do what it promises");
    kept(&global_phase.replace("exactly ", ""), 1);
    // `b` is not given back.
    err(
        &alone("fn f(inout a: qubit, b: qubit) given 00 expect exactly |0> { X(a); X(a); }"),
        "'f' does not return all qubits that it takes",
    );
}

/// The library functions that the design document shows.
#[test]
fn the_adders_of_the_design_document_work() {
    let page =
        include_str!("../../docs/development/rfc-stdlib-and-modules.md").replace("\r\n", "\n");
    let block = |start: &str| {
        let from = page.find(start).expect("a block with this function");
        page[from..]
            .split_once("\n```")
            .expect("the end of the block")
            .0
            .to_string()
    };
    kept(&block("fn full_adder("), 6);
    let parity = block("fn parity(");
    let other = PARITY.split_once("fn _parity_by_phase").unwrap().1;
    let other = other.split("// `same as`").next().unwrap();
    kept(&format!("{parity}\nfn _parity_by_phase{other}"), 3);
}

// ----------------------------------------------------------- gates need a purpose

#[test]
fn gates_of_an_inout_function_count_where_the_qubit_ends() {
    let functions = "fn plus(inout q: qubit) { H(q); }
        fn outer(inout q: qubit) { plus(q); }
        fn nothing(inout q: qubit) { return; }
        fn entangle(inout a: qubit, inout b: qubit) { CNOT(a, b); }
        fn both(inout a: qubit, inout b: qubit) { H(a); H(b); }
        fn read(inout q: qubit) -> cbit { qubit h = |0>; CNOT(q, h); return measure(h); }
        fn onto(b: qubit, inout a: qubit) { CNOT(b, a); }";
    for body in [
        "plus(a); return measure(a);",
        "nothing(a); return measure(b);",
        // The gate on `a` can change the result, because the call connects the two.
        "plus(a); entangle(a, b); return measure(b);",
        "plus(a); return read(a);",
        "plus(a); onto(a, b); return measure(b);",
    ] {
        ok(&alone(&format!(
            "fn f(a: qubit, b: qubit) -> cbit {{ {body} }}\n{functions}"
        )));
    }
    for (body, detail) in [
        ("plus(a); return measure(b);", "last changed at line 1"),
        ("outer(a); return measure(b);", "last changed at line 1"),
        ("both(a, b); return measure(b);", "last changed at line 1"),
        ("plus(a);\nX(a); return measure(b);", "last gate at line 2"),
        (
            "X(a);\nplus(a); return measure(b);",
            "last changed at line 2",
        ),
        (
            "X(a); nothing(a); return measure(b);",
            "last gate at line 1",
        ),
    ] {
        let program = alone(&format!(
            "fn f(a: qubit, b: qubit) -> cbit {{ {body} }}\n{functions}"
        ));
        let errors = err(
            &program,
            "Qubit 'a' is dropped, so its gates have no effect",
        );
        assert!(
            errors.len() == 1 && errors[0].contains(detail),
            "{}",
            errors.join("\n")
        );
    }
    // A promise sees the `inout` parameters, and no other ones.
    let hidden = "fn f(inout a: qubit, b: qubit) given 00 expect 1: 100% { X(a); H(b); }";
    err(
        &alone(hidden),
        "Qubit 'b' is dropped, so its gates have no effect",
    );
    kept(
        "fn f(a: qubit) given 0 expect |0> + |1> { plus(a); }\nfn plus(inout q: qubit) { H(q); }",
        1,
    );
}
