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

#[test]
fn user_function_call_is_rejected() {
    err(
        "fn prep() -> qubit { qubit q = |0>; H(q); return q; }
         fn main() -> int { let q: qubit = prep(); return 0; }",
        "Call to user-defined function 'prep' is not supported",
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
