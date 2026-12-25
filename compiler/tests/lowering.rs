//! Lowering (QirBuilder) tests: compile-time evaluation, unrolling, and the
//! rule that anything not representable is rejected instead of dropped.
mod common;
use common::{body, err, main_with, ok};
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
    let qasm = ok("fn helper() -> int { qubit z = |0>; X(z); return 0; }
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
    assert!(qasm.contains("qubit[4] q;"));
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
    assert!(qasm.contains("bit[2] c;"));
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
    assert!(qasm.contains("bit[4] c;"), "{}", qasm);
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
    assert!(qasm.contains("c[0] = measure q[0];") && qasm.contains("c[1] = measure q[1];"));
}

#[test]
fn a_call_in_an_index_runs_once() {
    let qasm = ok("fn idx(q: qubit) -> int { X(q); return 1; }
                   fn main() -> int { qubit q = |0>; qubit p = |0>; mut int a[3]; a[idx(q)] += 5; RX(a[1], p); return 0; }");
    assert_eq!(body(&qasm), vec!["x q[0];", "rx(5) q[1];"]);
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
    assert!(qasm.contains("h q[1];"));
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
        "at line 2: Division by zero (in 'f', called at line 5)",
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
    assert!(qasm.contains("bit[1] c;"), "{}", qasm);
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

#[test]
fn runtime_condition_with_quantum_ops_is_rejected() {
    err(
        &main_with("qubit a = |0>; qubit b = |0>; let r: cbit = measure(a); if (r == 1) { X(b); }"),
        "not supported by the OpenQASM 3 backend",
    );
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
    assert!(res.warnings[0].contains("not represented in the OpenQASM output"));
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
        "may exit early",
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
