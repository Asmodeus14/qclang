//! Lowering (QirBuilder) tests: compile-time evaluation, unrolling, and the
//! rule that anything not representable is rejected instead of dropped.
mod common;
use common::{body, err, main_with, ok, registers};
use qclang_compiler::qir::{QirGate, QirOp, QirValue};
use qclang_compiler::Compiler;

fn ops(src: &str) -> Vec<QirOp> {
    let res = Compiler::compile_with_stats(src, false).expect("compiles");
    let f = &res.ir.functions[0];
    f.blocks[&f.entry_block].ops.clone()
}

#[test]
fn only_main_is_lowered() {
    // Regression: every function was emitted into the same circuit.
    let qasm = ok("fn helper() -> qubit { qubit z = |0>; X(z); return z; }
                   fn main() -> int { qubit a = |0>; H(a); let r: cbit = measure(a); return 0; }");
    assert_eq!(body(&qasm), vec!["h q[0];", "c[0] = measure q[0];"]);
}

#[test]
fn missing_main_is_an_error() {
    err("fn helper() -> int { return 0; }", "no `main` function");
}

#[test]
fn rotation_angles_are_evaluated() {
    // Regression: RX/RY/RZ always emitted angle 0.
    let qasm = ok(&main_with(
        "qubit q = |0>; let t: float = 0.25; RX(1.5, q); RY(2 * t, q); RZ(-t, q);",
    ));
    assert_eq!(
        body(&qasm),
        vec!["rx(1.5) q[0];", "ry(0.5) q[0];", "rz(-0.25) q[0];"]
    );
}

#[test]
fn ir_records_angle() {
    let ops = ops(&main_with("qubit q = |0>; RZ(0.75, q);"));
    assert!(ops
        .iter()
        .any(|op| matches!(op, QirOp::ApplyGate { gate: QirGate::RZ(a), .. } if *a == 0.75)));
}

#[test]
fn constant_if_lowers_only_the_taken_branch() {
    // Regression: both branches used to be emitted.
    let qasm = ok(&main_with(
        "qubit q = |0>; let x: int = 1; if (x == 2) { X(q); } else { Z(q); }",
    ));
    assert_eq!(body(&qasm), vec!["z q[0];"]);
    let qasm = ok(&main_with(
        "qubit q = |0>; let x: int = 2; if (x == 2) { X(q); } else { Z(q); }",
    ));
    assert_eq!(body(&qasm), vec!["x q[0];"]);
}

#[test]
fn for_loop_unrolls_with_step() {
    // Regression: the step argument was ignored.
    let qasm = ok(&main_with(
        "qreg q[5] = |00000>; for i in range(0, 5, 2) { X(q[i]); }",
    ));
    assert_eq!(body(&qasm), vec!["x q[0];", "x q[2];", "x q[4];"]);
    let qasm = ok(&main_with(
        "qreg q[3] = |000>; for i in range(2, -1, -1) { H(q[i]); }",
    ));
    assert_eq!(body(&qasm), vec!["h q[2];", "h q[1];", "h q[0];"]);
}

#[test]
fn zero_step_is_rejected() {
    err(
        &main_with("for i in range(0, 3, 0) { }"),
        "step must not be zero",
    );
}

#[test]
fn qfor_body_is_lowered() {
    // Regression: `qfor` bodies were silently dropped.
    let qasm = ok(&main_with(
        "qreg q[2] = |00>; qfor i in range(0, 2) { H(q[i]); }",
    ));
    assert_eq!(body(&qasm), vec!["h q[0];", "h q[1];"]);
}

#[test]
fn while_loop_with_compile_time_condition_unrolls() {
    let qasm = ok(&main_with(
        "qreg q[3] = |000>; let mut i: int = 0; while (i < 3) { X(q[i]); i += 1; }",
    ));
    assert_eq!(body(&qasm), vec!["x q[0];", "x q[1];", "x q[2];"]);
}

#[test]
fn break_and_continue() {
    let qasm = ok(&main_with(
        "qreg q[4] = |0000>; for i in range(0, 4) { if (i == 1) { continue; } if (i == 3) { break; } X(q[i]); }",
    ));
    assert_eq!(body(&qasm), vec!["x q[0];", "x q[2];"]);
}

#[test]
fn nothing_after_return_is_emitted() {
    let qasm = ok("fn main() -> int { qubit q = |0>; H(q); return 0; X(q); }");
    assert_eq!(body(&qasm), vec!["h q[0];"]);
}

#[test]
fn infinite_loop_hits_iteration_budget() {
    err(&main_with("while (true) { }"), "exceeded");
}

#[test]
fn register_broadcast() {
    // Regression: `H(qreg)` was silently dropped.
    let qasm = ok(&main_with("qreg q[3] = |000>; H(q);"));
    assert_eq!(body(&qasm), vec!["h q[0];", "h q[1];", "h q[2];"]);
}

#[test]
fn ket_initialisation() {
    let qasm = ok(&main_with("qreg q[3] = |101>; qubit a = |1>;"));
    assert_eq!(body(&qasm), vec!["x q[0];", "x q[2];", "x q[3];"]);
    assert_eq!(registers(&qasm), ["qubit[3] q", "qubit[1] a"]);
}

#[test]
fn measurement_into_classical_register_slot() {
    let qasm = ok(&main_with(
        "qreg q[2] = |00>; mut cbit c[2]; c[1] = measure(q[0]); c[0] = measure(q[1]);",
    ));
    assert_eq!(
        body(&qasm),
        vec!["c[1] = measure q[0];", "c[0] = measure q[1];"]
    );
    assert_eq!(registers(&qasm), ["qubit[2] q", "bit[2] c"]);
}

#[test]
fn aliases_refer_to_the_same_qubit() {
    let qasm = ok(&main_with(
        "qubit a = |0>; let b: qubit = a; H(b); let c: qubit = X(b); let r: cbit = measure(c);",
    ));
    assert_eq!(
        body(&qasm),
        vec!["h q[0];", "x q[0];", "c[0] = measure q[0];"]
    );
}

#[test]
fn qubits_in_local_structs_and_tuples() {
    // Regression: operations through struct fields were silently dropped.
    let qasm = ok("struct P { a: qubit, b: qubit, };
                   fn main() -> int { let p: P = P { a: |0>, b: |0> }; H(p.a); CNOT(p.a, p.b); return 0; }");
    assert_eq!(body(&qasm), vec!["h q[0];", "cx q[0], q[1];"]);
    let qasm = ok(&main_with("let t: (qubit, qubit) = (|0>, |1>); X(t.0);"));
    assert_eq!(body(&qasm), vec!["x q[1];", "x q[0];"]);
}

// ------------------------------------------------------------ function calls

const READ: &str = "fn read(q: qubit) -> cbit { return measure(q); }";

#[test]
fn a_call_acts_on_the_callers_qubits() {
    let qasm = ok("fn flip(q: qubit, twice: bool) -> qubit { X(q); if (twice) { Z(q); } return q; }
                   fn main() -> int { qubit a = |0>; let b: qubit = flip(a, true); let c: qubit = flip(b, false); H(c); return 0; }");
    assert_eq!(
        body(&qasm),
        vec!["x q[0];", "z q[0];", "x q[0];", "h q[0];"]
    );
}

#[test]
fn each_call_gets_its_own_variables_and_qubits() {
    // `q`, `t` and `k` exist in `main` and in both calls of `pair`.
    let qasm = ok("fn pair(q: qubit, n: int) -> qubit {
                       qubit t = |0>; let mut k: int = n; k += 1; RX(k, t); CNOT(q, t); return t;
                   }
                   fn main() -> int {
                       qubit q = |1>; qubit t = |0>; let k: int = 7;
                       let a: qubit = pair(q, 1); let b: qubit = pair(t, 2);
                       RX(k, a); CNOT(a, b); return 0;
                   }");
    assert_eq!(
        body(&qasm),
        vec![
            "x q[0];",
            "rx(2) q[2];",
            "cx q[0], q[2];",
            "rx(3) q[3];",
            "cx q[1], q[3];",
            "rx(7) q[2];",
            "cx q[2], q[3];"
        ]
    );
}

#[test]
fn a_function_cannot_see_the_callers_variables() {
    err(
        "fn f() -> int { return k; } fn main() -> int { let k: int = 1; let x: int = f(); return x; }",
        "Variable 'k' not found",
    );
}

#[test]
fn values_and_registers_are_returned() {
    let qasm = ok("fn bell(q: qreg[2]) -> qreg[2] { H(q[0]); CNOT(q[0], q[1]); return q; }
                   fn half(x: float) -> float { return x / 2; }
                   fn index(n: int) -> int { for i in range(0, 9) { if (i * i == n) { return i; } } return 0; }
                   fn main() -> int {
                       qreg q[2] = |00>; let r: qreg[2] = bell(q);
                       RX(half(1), r[index(1)]); return 0;
                   }");
    assert_eq!(
        body(&qasm),
        vec!["h q[0];", "cx q[0], q[1];", "rx(0.5) q[1];"]
    );
}

#[test]
fn a_returned_measurement_lands_in_the_assigned_slot() {
    let qasm = ok(&format!(
        "{READ} {}",
        main_with("qreg q[3] = |000>; mut cbit c[3]; for i in range(0, 3) { c[2 - i] = read(q[i]); } qubit a = |0>; let r: cbit = read(a);")
    ));
    let expected = ["qubit[3] q", "qubit[1] a", "bit[3] c", "bit[1] r"];
    assert_eq!(registers(&qasm), expected);
    assert_eq!(
        body(&qasm),
        vec![
            "c[2] = measure q[0];",
            "c[1] = measure q[1];",
            "c[0] = measure q[2];",
            "c[3] = measure q[3];"
        ]
    );
}

#[test]
fn a_function_does_not_overwrite_the_callers_cbit() {
    let qasm = ok("fn f(mut c: cbit, q: qubit) -> cbit { c = measure(q); return c; }
                   fn main() -> int { qubit a = |1>; qubit b = |0>; let r: cbit = measure(a); let s: cbit = f(r, b); return 0; }");
    let expected = ["x q[0];", "c[0] = measure q[0];", "c[1] = measure q[1];"];
    assert_eq!(body(&qasm), expected);
}

#[test]
fn a_call_in_an_index_runs_once() {
    let qasm = ok("fn idx(q: qubit) -> int { X(q); let r: cbit = measure(q); return 1; }
                   fn main() -> int { qubit q = |0>; qubit p = |0>; mut int a[3]; a[idx(q)] += 5; RX(a[1], p); return 0; }");
    assert_eq!(
        body(&qasm),
        vec!["x q[0];", "c[0] = measure q[0];", "rx(5) q[1];"]
    );
}

#[test]
fn a_return_that_depends_on_a_measurement_ends_with_the_call() {
    let f = "fn f(r: cbit) -> int { if (r == 1) { return 1; } return 0; }";
    // The caller goes on either way...
    let qasm = ok(&format!(
        "{f} {}",
        main_with(
            "qubit a = |0>; qubit b = |0>; let r: cbit = measure(a); let x: int = f(r); H(b);"
        )
    ));
    assert!(body(&qasm).contains(&"h q[1];".to_string()));
    // ...but the returned value is not known at compile time.
    err(
        &format!(
            "{f} {}",
            main_with("qubit a = |0>; qubit b = |0>; let r: cbit = measure(a); RX(f(r), b);")
        ),
        "must be a compile-time",
    );
    err(
        "fn pick(r: cbit, p: qubit, q: qubit) -> qubit { if (r == 1) { return p; } return q; }
         fn main() -> int { qubit a = |0>; qubit p = |0>; qubit q = |0>; let r: cbit = measure(a); let x: qubit = pick(r, p, q); return 0; }",
        "Which qubit 'pick' returns depends on a measurement",
    );
}

#[test]
fn errors_inside_a_call_name_both_lines() {
    err(
        "fn f(n: int) -> int {\n return 1 / n;\n}\nfn main() -> int {\n let x: int = f(0);\n return 0;\n}",
        "at line 2:9: Division by zero (in 'f', called at line 5)",
    );
}

#[test]
fn inlining_is_bounded() {
    // Each function calls the next one twice: 2^40 calls.
    let mut src: String = (0..40)
        .map(|i| {
            format!(
                "fn f{i}(n: int) -> int {{ return f{0}(n) + f{0}(n); }}\n",
                i + 1
            )
        })
        .collect();
    src += "fn f40(n: int) -> int { return n; } fn main() -> int { return f0(1); }";
    err(&src, "Inlining exceeded 100000 function calls");

    let mut src: String = (0..80)
        .map(|i| format!("fn f{i}(n: int) -> int {{ return f{}(n); }}\n", i + 1))
        .collect();
    src += "fn f80(n: int) -> int { return n; } fn main() -> int { return f0(1); }";
    err(&src, "nested more than 64 deep");
}

#[test]
fn code_around_nested_calls_is_bounded() {
    // Regression: 60 calls that each stand in a long sum overflowed the stack.
    let program = |terms: usize| {
        let sum = " + 1".repeat(terms);
        let mut src: String = (0..60)
            .map(|i| format!("fn f{i}(n: int) -> int {{ return f{}(n){sum}; }}\n", i + 1))
            .collect();
        src += "fn f60(n: int) -> int { return n; } fn main() -> int { let x: int = f0(1); return 0; }";
        src
    };
    let check = move || {
        ok(&program(10));
        err(&program(900), "nested too deeply inside other calls");
    };
    let thread = std::thread::Builder::new().stack_size(64 << 20);
    thread.spawn(check).unwrap().join().expect("no crash");
}

// ---------------------------------------------------------- value conversions

#[test]
fn int_becomes_float_wherever_a_float_is_expected() {
    // Regression: these kept the int, so `/ 2` rounded the angle down to 0.
    let q = "qubit q = |0>;";
    for src in [
        format!(
            "struct P {{ a: float, }}; {}",
            main_with(&format!("{q} let p: P = P {{ a: 1 }}; RX(p.a / 2, q);"))
        ),
        main_with(&format!(
            "{q} let t: (float, int) = (1, 2); RX(t.0 / 2, q);"
        )),
        format!(
            "{} type Angle = float;",
            main_with(&format!("{q} let a: Angle = 1; RX(a / 2, q);"))
        ),
        format!(
            "fn f(x: float) -> float {{ return x / 2; }} {}",
            main_with(&format!("{q} RX(f(1), q);"))
        ),
        format!(
            "fn f() -> (float, int) {{ return (1, 2); }} {}",
            main_with(&format!("{q} let t: (float, int) = f(); RX(t.0 / 2, q);"))
        ),
    ] {
        assert_eq!(body(&ok(&src)), vec!["rx(0.5) q[0];"], "{}", src);
    }
}

#[test]
fn values_a_cbit_cannot_hold_are_rejected() {
    // Regression: these were ignored, so the bit stayed 0 in the output.
    for stmts in [
        "let c: cbit = 1;",
        "mut cbit c; c = 1;",
        "qubit q = |1>; let r: cbit = measure(q); mut cbit c[1]; c[0] = r;",
    ] {
        err(&main_with(stmts), "A cbit can only start as 0");
    }
    // A second name for a result needs no second bit.
    let qasm = ok(&main_with(
        "qubit q = |1>; let r: cbit = measure(q); let s: cbit = r;",
    ));
    assert_eq!(registers(&qasm), ["qubit[1] q", "bit[1] r"]);
}

#[test]
fn array_initializers_are_rejected() {
    // Regression: the initializer was ignored.
    err(
        &main_with("mut int a[2] = 7;"),
        "Arrays cannot be initialized",
    );
}

#[test]
fn qif_is_rejected() {
    err(
        &main_with("qubit c = |0>; qubit t = |0>; qif (c) { X(t); }"),
        "`qif` is parsed but not supported",
    );
}

/// Measures `a` into `c` (bit 0), then runs `stmts` with `b` and `d` unused.
fn after_measuring(stmts: &str) -> String {
    main_with(&format!(
        "qubit a = |0>; qubit b = |0>; qubit d = |0>; mut cbit c; H(a); c = measure(a); {}",
        stmts
    ))
}

/// The output of [`after_measuring`], without its first two instructions.
fn measured(stmts: &str) -> String {
    body(&ok(&after_measuring(stmts)))[2..].join(" ")
}

#[test]
fn measured_if_becomes_an_openqasm_if() {
    let qasm = ok(&after_measuring(
        "if (c == 1) { X(b); if (c == 0) { Z(b); } } else { H(b); CNOT(b, d); }",
    ));
    assert!(
        qasm.ends_with(
            "
if (c[0] == true) {
  x b[0];
  if (c[0] == false) {
    z b[0];
  }
} else {
  h b[0];
  cx b[0], d[0];
}
"
        ),
        "{}",
        qasm
    );
}

#[test]
fn measured_conditions_reduce_to_one_test_of_one_bit() {
    let one = "if (c[0] == true) { x q[1]; }";
    let zero = "if (c[0] == false) { x q[1]; }";
    for (condition, expected) in [
        ("c == 1", one),
        ("1 == c", one),
        ("c != 0", one),
        ("!(c == 0)", one),
        ("c == 1 & c != 0", one),
        ("(c == 1) == true", one),
        ("c == 0", zero),
        ("c != 1", zero),
        ("!(c == 1) | false", zero),
        // Decided at compile time, because a bit is 0 or 1.
        ("c == c", "x q[1];"),
        ("c == 0 | c == 1", "x q[1];"),
        ("c == 2", ""),
        ("c == 0 & c == 1", ""),
    ] {
        let got = measured(&format!("if ({}) {{ X(b); }}", condition));
        assert_eq!(got, expected, "{}", condition);
    }
    // An empty first branch is left out.
    assert_eq!(measured("if (c == 1) { } else { X(b); }"), zero);
}

#[test]
fn a_condition_can_measure_or_come_from_a_function() {
    assert_eq!(
        measured("if (measure(b) == 1) { X(d); }"),
        "c[1] = measure q[1]; if (c[1] == true) { x q[2]; }"
    );
    let program = after_measuring("if (is_one(c)) { X(b); }");
    let qasm = ok(&format!(
        "fn is_one(m: cbit) -> bool {{ return m == 1; }}\n{}",
        program
    ));
    assert_eq!(body(&qasm)[2..].join(" "), "if (c[0] == true) { x q[1]; }");
}

#[test]
fn a_stored_condition_keeps_the_result_it_was_made_from() {
    // The second measurement must not overwrite the bit that `f` tests.
    let expected = "c[1] = measure q[1]; if (c[0] == true) { x q[2]; }";
    for stmts in [
        "let f: bool = c == 1; c = measure(b); if (f) { X(d); }",
        "let mut f: bool = false; f = c == 1; c = measure(b); if (f) { X(d); }",
        "let r: cbit = c; c = measure(b); if (r == 1) { X(d); }",
    ] {
        assert_eq!(measured(stmts), expected, "{}", stmts);
    }
    // An assignment is also an expression; its value is the same bit.
    assert_eq!(
        body(&ok(&main_with(
            "qreg q[3] = |000>; mut cbit c; let r: cbit = (c = measure(q[0])); c = measure(q[1]); if (r == 1) { X(q[2]); }"
        ))),
        [
            "c[0] = measure q[0];",
            "c[1] = measure q[1];",
            "if (c[0] == true) {",
            "x q[2];",
            "}"
        ]
    );
    // The two sides of `&` are different results of `c`.
    err(
        &after_measuring("if (c == 1 & (c = measure(b)) == 1) { X(d); }"),
        "can only test one measured bit",
    );
    err(
        &format!(
            "fn read(q: qubit) -> cbit {{ return measure(q); }}\n{}",
            after_measuring("if (c == 1 & (c = read(b)) == 1) { X(d); }")
        ),
        "can only test one measured bit",
    );
}

#[test]
fn conditions_on_several_bits_need_nested_ifs() {
    for condition in ["c == 1 & r == 1", "c == r", "f"] {
        let stmts = format!(
            "let r: cbit = measure(b); let mut f: bool = false; if (c == r) {{ f = true; }} if ({}) {{ X(d); }}",
            condition
        );
        err(&after_measuring(&stmts), "put one `if` inside another");
    }
    assert_eq!(
        measured("let r: cbit = measure(b); if (c == 1) { if (r == 1) { X(d); } }"),
        "c[1] = measure q[1]; if (c[0] == true) { if (c[1] == true) { x q[2]; } }"
    );
}

#[test]
fn variables_are_joined_after_a_measured_if() {
    // Both branches agree, so the value is still known.
    assert_eq!(
        measured(
            "let mut x: float = 0.1; if (c == 1) { X(b); x = 0.2; } else { x = 0.2; } RX(x, d);"
        ),
        "if (c[0] == true) { x q[1]; } rx(0.2) q[2];"
    );
    err(
        &after_measuring("let mut x: float = 0.1; if (c == 1) { x = 0.2; } RX(x, d);"),
        "Rotation angle must be a compile-time",
    );
    // Both branches start from the same values.
    assert_eq!(
        measured("let mut n: int = 1; if (c == 1) { n = 2; RX(n, b); } else { RX(n, b); }"),
        "if (c[0] == true) { rx(2) q[1]; } else { rx(1) q[1]; }"
    );
    // One branch would leave the result in another bit.
    err(
        &after_measuring("let old: cbit = c; if (old == 1) { c = measure(b); }"),
        "'c' holds after this `if` depends on a measurement",
    );
}

#[test]
fn compound_values_are_compared_and_joined_by_content() {
    let structs = |stmts: &str| {
        let program = after_measuring(stmts);
        format!("struct P {{ x: float, y: float }};\n{}", program)
    };
    // The order in which fields are written does not matter.
    let one = "let mut p: P = P { x: 1.0, y: 2.0 };";
    err(
        &structs(&format!(
            "{} if (c == 1) {{ p = P {{ y: 1.0, x: 2.0 }}; }} RX(p.x, b);",
            one
        )),
        "Rotation angle must be a compile-time",
    );
    let same = format!(
        "{} if (c == 1) {{ p = P {{ y: 2.0, x: 1.0 }}; }} RX(p.x, b); if (p == P {{ y: 2.0, x: 1.0 }}) {{ X(b); }}",
        one
    );
    assert_eq!(body(&ok(&structs(&same)))[2..], ["rx(1) q[1];", "x q[1];"]);
    // Regression: these compared which bits the tuples hold, not their values.
    let tuples = "let r: cbit = measure(b); let t: (cbit, int) = (c, 1); let u: (cbit, int) = (r, N); if (t == u) { X(d); } else { Z(d); }";
    err(
        &after_measuring(&tuples.replace('N', "1")),
        "can only test one measured bit",
    );
    assert_eq!(
        measured(&tuples.replace('N', "2")),
        "c[1] = measure q[1]; z q[2];"
    );
    assert_eq!(
        measured("let t: (float, int) = (1, 1); let u: (int, int) = (1, 1); if (t == u) { X(b); }"),
        "x q[1];"
    );
}

#[test]
fn large_ints_are_compared_exactly() {
    // As floats these two are equal.
    let (n, next) = ("9007199254740992", "9007199254740993");
    for (condition, expected) in [("==", ""), ("!=", "x q[1];"), ("<", "x q[1];"), (">=", "")] {
        let stmts = format!("if ({} {} {}) {{ X(b); }}", n, condition, next);
        assert_eq!(measured(&stmts), expected, "{}", condition);
    }
}

#[test]
fn a_measurement_in_a_branch_uses_the_same_bit() {
    assert_eq!(
        measured("if (c == 1) { c = measure(b); } else { H(b); c = measure(b); } if (c == 1) { X(d); }"),
        "if (c[0] == true) { c[0] = measure q[1]; } else { h q[1]; c[0] = measure q[1]; } if (c[0] == true) { x q[2]; }"
    );
}

#[test]
fn a_result_that_may_be_missing_does_not_keep_an_older_one() {
    // `f` returns 0 if it does not measure, but `c` already holds a result.
    let program = after_measuring("let r: cbit = measure(b); c = f(d, r);");
    let qasm = ok(&format!(
        "fn f(q: qubit, m: cbit) -> cbit {{ mut cbit s; if (m == 1) {{ s = measure(q); }} return s; }}\n{}",
        program
    ));
    assert_eq!(
        body(&qasm)[3..].join(" "),
        "if (c[1] == true) { c[2] = measure q[2]; }"
    );
}

#[test]
fn functions_can_return_from_a_measured_if() {
    let call = |function: &str| format!("{}\n{}", function, after_measuring("H(f(b, c));"));
    let expected = "if (c[0] == true) { x q[1]; } h q[1];";
    for function in [
        "fn f(q: qubit, m: cbit) -> qubit { if (m == 1) { X(q); return q; } return q; }",
        "fn f(q: qubit, m: cbit) -> qubit { if (m == 1) { X(q); return q; } else { return q; } }",
    ] {
        assert_eq!(body(&ok(&call(function)))[2..].join(" "), expected);
    }
    err(
        &call("fn f(q: qubit, m: cbit) -> qubit { if (m == 1) { return q; } qubit z = |0>; return z; }"),
        "would run only for some measurement results",
    );
    err(
        &format!(
            "fn pick(q: qubit, r: qubit, m: cbit) -> qubit {{ if (m == 1) {{ return q; }} return r; }}\n{}",
            after_measuring("H(pick(b, d, c));")
        ),
        "Which qubit 'pick' returns depends on a measurement result",
    );
}

#[test]
fn a_measured_break_does_not_hide_the_code_after_the_loop() {
    // Regression: the loop was lowered as if the `break` never happened, so
    // the gate was silently left out of all three programs.
    for (stmts, reason) in [
        ("for i in range(0, 3) { if (c == 1) { break; } return 0; } X(b);", "the loop at line 2 may return"),
        ("for i in range(0, 3) { if (c == 1) { continue; } return 0; } X(b);", "the loop at line 2 may return"),
        (
            "let mut n: int = 0; for i in range(0, 3) { if (c == 1) { break; } n = n + 1; } if (n == 3) { return 0; } X(b);",
            "the `if` at line 2 may return",
        ),
    ] {
        err(&after_measuring(stmts), reason);
    }
    // Without a `return`, the code after the loop always runs.
    assert_eq!(
        measured(
            "let mut n: int = 0; for i in range(0, 3) { if (c == 1) { break; } n = n + 1; } X(b);"
        ),
        "x q[1];"
    );
    err(
        &after_measuring("for i in range(0, 3) { X(b); if (c == 1) { break; } }"),
        "Quantum operations inside a loop with a `break` or `continue`",
    );
    err(
        &after_measuring("while (c == 1) { X(b); }"),
        "Quantum operations inside a `while` loop",
    );
}

/// How often a loop runs its condition is as unknown as how often it runs its body. Regression: all
/// of these conditions were skipped, so `X` was there or not as if the loop had never run them.
#[test]
fn a_condition_in_a_measured_loop_can_change_variables() {
    let after = |loops: &str| {
        after_measuring(&format!(
            "let mut v: bool = false; let mut n: int = 0; int e[3]; {loops} if (v | n > 0) {{ X(b); }}"
        ))
    };
    for loops in [
        // Without a condition, this was always right.
        "while (c == 1) { v = true; }",
        "while (c == 1) { if (v = true) { } }",
        "while (c == 1) { if (c == 0) { } else if (v = true) { } }",
        "while (c == 1) { if (!(v = true)) { } }",
        "while (c == 1) { if (true && (v = true)) { } }",
        "while (c == 1) { if (false || (v = true)) { } }",
        "while (c == 1) { if (c == 1 && (v = true)) { } }",
        "while (c == 1) { if (e[n = 2] == 0) { } }",
        "while (c == 1) { let t: (int, bool) = (1, v = true); }",
        "while (c == 1) { while ((n += 1) < 3) { } }",
        "while (c == 1) { while (c == 1) { if (v = true) { } } }",
        "while (c == 1) { for i in range(n = 1, 3) { } }",
        "while (c == 1) { for i in range(0, n = 3) { } }",
        "while (c == 1) { for i in range(0, 3, n = 1) { } }",
        "while (c == 1) { for i in range(0, 3) { if (v = true) { } } }",
        // The condition of the loop itself, also in a loop that a `break` ends.
        "while (c == 1 & (n += 1) < 9) { }",
        "while (c == 1 && (n += 1) < 9) { }",
        "while (c == 1 || (n += 1) < 9) { }",
        "while ((n += 1) < 5) { if (c == 1) { break; } }",
        "while ((n += 1) < 5) { if (c == 1) { continue; } }",
        "for i in range(0, 3) { if (c == 1) { break; } if (v = true) { } }",
    ] {
        // The loop alone is no error, because it changes nothing in the circuit.
        let alone = Compiler::compile_with_stats(
            &after_measuring(&format!(
                "let mut v: bool = false; let mut n: int = 0; int e[3]; {loops}"
            )),
            false,
        );
        assert!(alone.is_ok(), "{loops}: {:?}", alone.err());
        err(
            &after(loops),
            "can only test one measured bit against 0 or 1",
        );
    }
    err(
        &after_measuring("let mut n: int = 0; while (c == 1) { if ((n = 1) == 1) { } } RX(n, b);"),
        "must be a compile-time numeric constant",
    );
}

/// Regression: the operation was in the output once, however often the loop would have run it.
#[test]
fn a_measured_loop_has_no_quantum_operations_in_a_condition() {
    let gate = "fn flip(inout q: qubit) -> int { X(q); return 1; }
        fn deep(inout q: qubit) -> int { return flip(q) + 1; }
        fn fresh() -> bool { qubit z = |0>; let m: cbit = measure(z); return m == 1; }
        fn hidden() -> bool { return fresh(); }
        fn drop(q: qubit) -> int { return 1; }";
    let program = |loops: &str| {
        let main = after_measuring(&format!("qreg q[4] = |1111>; let mut i: int = 0; {loops}"));
        format!("{gate}\n{main}")
    };
    for loops in [
        "while (measure(q[i]) == 1) { i += 1; }",
        "while (measure(b) == 1) { }",
        "while (i < 3 & measure(q[i]) == 1) { i += 1; }",
        "while (i < 3 && measure(q[i]) == 1) { i += 1; }",
        "while (!(measure(q[i]) == 0)) { i += 1; }",
        // Skipped in the first round, but not in the next one.
        "while (c == 1 || i == 1 && measure(q[i]) == 1) { i += 1; }",
        "while (i < 1 || measure(q[i]) == 1) { i += 1; }",
        // A gate and a new qubit in a function, and a qubit that moves.
        "while (flip(b) == 1 & c == 1) { }",
        "while (deep(b) == 2 & c == 1) { }",
        "while (fresh()) { }",
        "while (hidden()) { }",
        "while (drop(q[i]) == 1 & c == 1) { i += 1; }",
        // The condition is known, but a measured `break` ends the loop.
        "while (flip(b) == 1) { if (c == 1) { break; } }",
        "while (i == 0 | measure(b) == 1) { if (c == 1) { break; } i += 1; }",
    ] {
        err(
            &program(loops),
            "Quantum operations in the condition of a loop that a measurement controls are not supported",
        );
    }
    for body in [
        "if (measure(q[i]) == 1) { }",
        "if (c == 0) { } else if (measure(q[i]) == 1) { }",
        "if (c == 0 && measure(q[i]) == 1) { }",
        "while (measure(q[i]) == 1) { i += 1; }",
        "while (i < 3) { if (flip(b) == 1) { } i += 1; }",
        "for i in range(flip(b), 3) { }",
        "for i in range(0, flip(b)) { }",
        "for i in range(0, 3, deep(b)) { }",
    ] {
        err(
            &program(&format!("while (c == 1) {{ {body} }}")),
            "Quantum operations inside a `while` loop",
        );
        err(
            &program(&format!(
                "for k in range(0, 3) {{ if (c == 1) {{ break; }} {body} }}"
            )),
            "Quantum operations inside a loop with a `break` or `continue`",
        );
    }
}

#[test]
fn loops_with_known_conditions_can_have_quantum_operations_everywhere() {
    let program = |stmts: &str| {
        let flip = "fn flip(inout q: qubit) -> int { X(q); return 1; }";
        format!("{flip}\n{}", after_measuring(stmts))
    };
    let result = |stmts: &str| body(&ok(&program(stmts)))[2..].join(" ");
    for (stmts, expected) in [
        (
            "let mut i: int = 0; while (flip(b) + i < 3) { Z(b); i += 1; }",
            "x q[1]; z q[1]; x q[1]; z q[1]; x q[1];",
        ),
        // Measured once, but the loop ends in any case.
        (
            "while (measure(b) == 1 && false) { X(d); }",
            "c[1] = measure q[1];",
        ),
        ("while (false && measure(b) == 1) { X(d); }", ""),
        // The range is calculated once.
        (
            "for i in range(0, flip(b)) { if (c == 1) { break; } }",
            "x q[1];",
        ),
        (
            "qreg q[2] = |00>; for i in range(0, 2) { if (measure(q[i]) == 1 && i == 5) { X(d); } break; }",
            "c[1] = measure q[3];",
        ),
        // An assignment in a condition that is known.
        (
            "let mut n: int = 0; while ((n += 1) < 3) { X(b); } if (n == 3) { Z(b); }",
            "x q[1]; x q[1]; z q[1];",
        ),
    ] {
        assert_eq!(result(stmts), expected, "{stmts}");
    }
    let each = "qreg q[2] = |11>; mut cbit e[2]; let mut i: int = 0;
        while (i < 2) { e[i] = measure(q[i]); if (e[i] == 1) { X(b); } i += 1; }";
    assert!(result(each).ends_with(
        "c[1] = measure q[3]; if (c[1] == true) { x q[1]; } c[2] = measure q[4]; if (c[2] == true) { x q[1]; }"
    ));
}

/// Outside of a loop, a condition is calculated once, so all of this has a place in the output.
#[test]
fn conditions_of_a_measured_if_can_measure_and_assign() {
    assert_eq!(
        measured("if (c == 1) { X(b); } else if (measure(b) == 1) { X(d); }"),
        "if (c[0] == true) { x q[1]; } else { c[1] = measure q[1]; if (c[1] == true) { x q[2]; } }"
    );
    let start = "let mut v: bool = false;";
    for change in [
        "if (c == 1) { if (v = true) { } }",
        "if (c == 1) { } else if (v = true) { }",
        "if (c == 1 && (v = true)) { }",
        "if (c == 1 || (v = true)) { }",
    ] {
        err(
            &after_measuring(&format!("{start} {change} if (v) {{ X(b); }}")),
            "can only test one measured bit against 0 or 1",
        );
    }
    // On every path, so the value is known.
    assert_eq!(
        measured(&format!(
            "{start} if ((v = true) && c == 1) {{ }} if (v) {{ X(b); }}"
        )),
        "x q[1];"
    );
}

#[test]
fn a_measured_loop_can_call_classical_functions() {
    let functions = "fn add(a: int, b: int) -> int { return a + b; }
        fn twice(a: int) -> int { return add(a, a); }
        fn is_one(m: cbit) -> bool { return m == 1; }";
    for loops in [
        "while (is_one(c)) { n += 1; }",
        "while (c == 1) { n = add(n, 1); }",
        "while (c == 1 && twice(n) < 9) { n = twice(n); }",
        "while (c == 1) { for i in range(add(0, 1), twice(2)) { n += i; } }",
        "for i in range(0, 3) { if (is_one(c)) { break; } n = twice(n); }",
    ] {
        let program = |then: &str| {
            let main = after_measuring(&format!("let mut n: int = 1; {loops} {then}"));
            format!("{functions}\n{main}")
        };
        assert_eq!(body(&ok(&program("X(b);")))[2..], ["x q[1];"], "{loops}");
        if loops.contains("n = ") || loops.contains("n +=") {
            err(
                &program("RX(n, b);"),
                "must be a compile-time numeric constant",
            );
        }
    }

    // Each function calls the one before it twice. Looking at every call would never end.
    let mut source = "fn f0(a: int) -> int { return a; }\n".to_string();
    for i in 1..200 {
        let before = i - 1;
        source += &format!("fn f{i}(a: int) -> int {{ return f{before}(a) + f{before}(a); }}\n");
    }
    ok(&(source + &after_measuring("let mut n: int = 1; while (c == 1) { n = f199(n); }")));
}

/// A variable inside the loop does not change one outside that has the same name.
#[test]
fn a_measured_loop_can_reuse_names() {
    for loops in [
        "while (c == 1) { let mut n: int = 0; while ((n += 1) < 3) { } }",
        "while (c == 1) { let mut n: int = 0; if ((n = 2) == 2) { n = 3; } }",
        "for i in range(0, 3) { if (c == 1) { break; } let mut n: int = 0; n = 2; }",
    ] {
        let stmts = format!("let mut n: int = 5; {loops} RX(n, b);");
        assert_eq!(measured(&stmts), "rx(5) q[1];", "{loops}");
    }
    for loops in [
        // Before and after the inner variable exists.
        "while (c == 1) { n = 1; let mut n: int = 0; }",
        "while (c == 1) { { let mut n: int = 0; } n = 1; }",
        "while (c == 1) { for n in range(0, 2) { } n = 1; }",
        "while (c == 1) { let mut n: int = (n = 1); }",
    ] {
        err(
            &after_measuring(&format!("let mut n: int = 5; {loops} RX(n, b);")),
            "must be a compile-time numeric constant",
        );
    }
}

#[test]
fn a_cbit_cannot_be_set_under_a_measurement() {
    // Regression: these assignments were ignored with only a warning.
    for stmts in [
        "if (c == 1) { c = 1; }",
        "while (c == 1) { c = 1; }",
        "mut cbit e[2]; while (c == 1) { e[0] = 1; }",
    ] {
        err(&after_measuring(stmts), "A cbit can only start as 0");
    }
}

#[test]
fn depth_counts_the_longer_branch() {
    let depth = |stmts: &str| {
        let src = after_measuring(stmts);
        let stats = Compiler::compile_with_stats(&src, false).unwrap().stats;
        (stats.gates, stats.depth)
    };
    assert_eq!(depth(""), (1, 2));
    // `X(b)` has to wait for the measurement, although `b` is unused.
    assert_eq!(depth("if (c == 1) { X(b); }"), (2, 3));
    assert_eq!(depth("if (c == 1) { X(b); } else { H(b); Z(b); }"), (4, 4));
    assert_eq!(
        depth("if (c == 1) { X(b); } else { H(d); Z(d); } X(b);"),
        (5, 4)
    );
    // The next measurement into the tested bit comes after the `if`.
    assert_eq!(depth("if (c == 1) { X(b); } c = measure(d);"), (2, 4));
}

#[test]
fn runtime_condition_classical_only_is_a_warning() {
    let res = Compiler::compile_with_stats(
        &main_with(
            "qubit a = |0>; let r: cbit = measure(a); let mut s: int = 0; if (r == 1) { s = 1; }",
        ),
        false,
    )
    .unwrap();
    assert_eq!(res.warnings.len(), 1);
    let warning = res.warnings[0].to_string();
    assert!(warning.contains("not represented in the OpenQASM output"));
}

#[test]
fn runtime_value_cannot_drive_a_loop_bound() {
    err(
        &main_with(
            "qreg q[2] = |00>; let r: cbit = measure(q[0]); let mut n: int = 0; if (r == 1) { n = 1; } for i in range(0, n) { }",
        ),
        "must be a compile-time integer constant",
    );
}

#[test]
fn quantum_op_after_runtime_early_return_is_rejected() {
    err(
        &main_with("qubit a = |0>; qubit b = |0>; let r: cbit = measure(a); if (r == 1) { return 1; } H(b);"),
        "would run only for some measurement results, because the `if` at line 2 may return",
    );
}

#[test]
fn integer_division_by_zero_is_rejected() {
    err(&main_with("let x: int = 1 / 0;"), "Division by zero");
}

#[test]
fn empty_registers_are_not_declared() {
    let declares = |qasm: &str, ty: &str| qasm.lines().any(|l| l.starts_with(ty));
    let qasm = ok(&main_with("qubit q = |0>; H(q);"));
    assert!(declares(&qasm, "qubit[") && !declares(&qasm, "bit["));
    let qasm = ok(&main_with(""));
    assert!(!declares(&qasm, "qubit[") && !declares(&qasm, "bit["));
}

#[test]
fn ir_is_explicit_about_qubits_and_cbits() {
    let ops = ops(&main_with("qubit a = |1>; let r: cbit = measure(a);"));
    assert!(matches!(ops[0], QirOp::AllocQubit { .. }));
    assert!(matches!(ops[1], QirOp::AllocCbit { .. }));
    assert!(matches!(&ops[2], QirOp::Measure { qubit, cbit } if qubit.0 == 0 && cbit.0 == 0));
    assert!(matches!(ops[3], QirOp::Return { .. }));
    assert!(ops
        .iter()
        .all(|op| !matches!(op, QirOp::ApplyGate { args, .. } if args.iter().any(|a| !matches!(a, QirValue::Qubit(_))))));
}

#[test]
fn ir_text_dump() {
    let res = Compiler::compile_with_stats(
        &main_with("qubit a = |0>; H(a); let r: cbit = measure(a);"),
        false,
    )
    .unwrap();
    let text = res.ir.to_text();
    assert!(text.starts_with("; QCLang internal IR (not QIR-Alliance/LLVM QIR)"));
    assert!(text.contains("q0 = alloc_qubit |0>"));
    assert!(text.contains("apply h q0"));
    assert!(text.contains("c0 = measure q0"));
}

#[test]
fn statistics_and_depth() {
    let stats = |src: &str| {
        Compiler::compile_with_stats(&main_with(src), false)
            .unwrap()
            .stats
    };
    // parallel single-qubit gates share one layer
    let s = stats("qreg q[3] = |000>; H(q);");
    assert_eq!(
        (s.qubits, s.cbits, s.gates, s.measurements, s.depth),
        (3, 0, 3, 0, 1)
    );
    // a CNOT chain is sequential
    let s = stats("qreg q[3] = |000>; CNOT(q[0], q[1]); CNOT(q[1], q[2]);");
    assert_eq!(s.depth, 2);
    // SWAP is one instruction in stdgates.inc
    let s = stats("qubit a = |0>; qubit b = |0>; SWAP(a, b);");
    assert_eq!((s.gates, s.depth), (1, 1));
    // measurements writing the same classical bit are ordered
    let s = stats("qreg q[2] = |00>; mut cbit c[1]; c[0] = measure(q[0]); c[0] = measure(q[1]);");
    assert_eq!((s.measurements, s.depth), (2, 2));
    // |1> preparation counts as a gate
    let s = stats("qubit a = |1>;");
    assert_eq!((s.gates, s.depth), (1, 1));
}

#[test]
fn ir_ops_carry_source_locations() {
    let src = "fn main() -> int {\n    qubit a = |0>;\n    H(a);\n    let r: cbit = measure(a);\n    return 0;\n}\n";
    let res = Compiler::compile_with_stats(src, false).unwrap();
    let f = &res.ir.functions[0];
    let block = &f.blocks[&f.entry_block];
    assert_eq!(block.locs.len(), block.ops.len());
    let loc_of = |pred: &dyn Fn(&QirOp) -> bool| {
        let i = block.ops.iter().position(pred).unwrap();
        block.loc(i).map(|l| (l.line, l.column))
    };
    assert_eq!(
        loc_of(&|op| matches!(op, QirOp::AllocQubit { .. })),
        Some((2, 5))
    );
    assert_eq!(
        loc_of(&|op| matches!(op, QirOp::ApplyGate { .. })),
        Some((3, 5))
    );
    assert_eq!(
        loc_of(&|op| matches!(op, QirOp::Measure { .. })),
        Some((4, 19))
    );
    assert_eq!(f.describe_qubit(qclang_compiler::qir::QubitId(0)), "a (q0)");
}

#[test]
fn optimizer_keeps_locations_in_sync() {
    let src = main_with("qreg q[2] = |00>; qubit s = |0>; H(q[0]); X(q[0]); X(q[0]); H(q[0]); X(s); H(q[1]); let r: cbit = measure(q[1]);");
    let res = Compiler::compile_with_stats(&src, true).unwrap();
    let f = &res.ir.functions[0];
    let block = &f.blocks[&f.entry_block];
    assert_eq!(block.locs.len(), block.ops.len());
    // the surviving H(q[1]) still points at its own source position
    let i = block
        .ops
        .iter()
        .position(|op| matches!(op, QirOp::ApplyGate { .. }))
        .unwrap();
    let col = src.lines().nth(1).unwrap().find("H(q[1])").unwrap() + 1;
    assert_eq!(block.loc(i).map(|l| (l.line, l.column)), Some((2, col)));
}

#[test]
fn register_elements_are_named() {
    let res =
        Compiler::compile_with_stats(&main_with("qreg data[2] = |00>; qubit anc = |1>;"), false)
            .unwrap();
    let f = &res.ir.functions[0];
    let names: Vec<String> = (0..3)
        .map(|i| f.describe_qubit(qclang_compiler::qir::QubitId(i)))
        .collect();
    assert_eq!(names, vec!["data[0] (q0)", "data[1] (q1)", "anc (q2)"]);
}

#[test]
fn a_calculation_that_fails_says_what_is_wrong() {
    let big = "let big: int = 9223372036854775807; let n: int = big + 1;";
    err(
        &main_with(big),
        "The result of `+` does not fit into an int",
    );
    // Not a number, which is neither smaller nor larger than anything.
    let nan = "let zero: float = 0.0; if (zero / zero < 1.0) { qubit q = |0>; }";
    err(&main_with(nan), "Cannot evaluate `<` on these values");
}
