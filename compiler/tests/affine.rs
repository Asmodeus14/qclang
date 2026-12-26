//! Affine ownership rules for quantum values. Every rule has a valid and an
//! invalid example. Rules that need unrolling are enforced by the IR verifier;
//! those tests are marked as such.
mod common;
use common::{err, main_with, ok};

// --- no cloning (move semantics) -------------------------------------------

#[test]
fn binding_moves_a_qubit() {
    ok(&main_with("qubit a = |0>; let b: qubit = a; H(b);"));
    err(
        &main_with("qubit a = |0>; let b: qubit = a; H(a);"),
        "Use of moved quantum value 'a'",
    );
}

#[test]
fn gate_result_moves_its_operand() {
    // `let b = H(a)` acts on `a` in place and moves it into `b`.
    ok(&main_with("qubit a = |0>; let b: qubit = H(a); X(b);"));
    err(
        &main_with("qubit a = |0>; let b: qubit = H(a); X(a);"),
        "moved",
    );
}

#[test]
fn passing_to_a_function_moves() {
    err(
        "fn take(q: qubit) -> () { H(q); return; }
         fn main() -> int { qubit a = |0>; take(a); X(a); return 0; }",
        "Use of moved quantum value 'a'",
    );
}

#[test]
fn moves_through_computed_indices_are_tracked() {
    // Regression: `q[i]` could still be used after it was moved.
    let keep = "fn keep(q: qubit) -> () { return; }";
    let with = |stmts: &str| format!("{keep} {}", main_with(stmts));
    let q = "qreg q[2] = |00>; let i: int = 1;";
    err(
        &with(&format!("{q} keep(q[i]); X(q[1]);")),
        "Use of moved quantum value 'q[1] (q1)'",
    );
    err(&with(&format!("{q} keep(q[i]); X(q);")), "moved");
    err(
        &with(&format!("{q} let a: qubit = q[i]; X(q[1]);")),
        "moved",
    );
    err(
        "fn two(a: qubit, b: qubit) -> () { return; }
         fn main() -> int { qreg q[2] = |00>; let i: int = 0; two(q[0], q[i]); return 0; }",
        "moved",
    );
    ok(&with(&format!("{q} keep(q[i]); X(q[0]);")));
}

/// `f(q, n)` with the given body; `keep` moves its argument.
fn in_function(body: &str) -> String {
    format!(
        "fn keep(q: qubit) -> () {{ return; }}
         fn f(q: qubit, n: int) -> int {{ {body} }}
         fn main() -> int {{ return 0; }}"
    )
}

#[test]
fn a_branch_that_returns_does_not_affect_the_code_after_it() {
    ok(
        "fn f(q: qubit, n: int) -> qubit { if (n == 0) { return q; } H(q); return q; }
        fn main() -> int { qubit a = |0>; let b: qubit = f(a, 1); X(b); return 0; }",
    );
    for body in [
        "if (n == 0) { let r: cbit = measure(q); return 1; } H(q); return 0;",
        "if (n == 0) { H(q); } else { keep(q); return 1; } H(q); return 0;",
        "if (n == 0) { if (n == 1) { keep(q); return 1; } else { keep(q); return 2; } } H(q); return 0;",
        "for i in range(0, n) { if (i == 2) { keep(q); return 1; } H(q); } H(q); return 0;",
        "for i in range(0, n) { keep(q); return 1; } H(q); return 0;",
    ] {
        ok(&in_function(body));
    }
}

#[test]
fn a_branch_that_does_not_always_return_still_counts() {
    for (body, needle) in [
        ("if (n == 0) { keep(q); } H(q); return 0;", "possibly moved"),
        ("if (n == 0) { keep(q); } else { return 1; } H(q); return 0;", "moved"),
        ("if (n == 0) { keep(q); if (n == 1) { return 1; } } H(q); return 0;", "possibly moved"),
        ("if (n == 0) { return 1; } else { keep(q); } H(q); return 0;", "moved"),
        // The `return` ends the loop body, but `break` gets past it.
        ("for i in range(0, 2) { if (n == 1) { let r: cbit = measure(q); break; } return 1; } H(q); return 0;", "inside a loop"),
        ("for i in range(0, 2) { if (n == 1) { keep(q); continue; } return 1; } return 0;", "inside a loop"),
        ("while (n > 0) { keep(q); } return 0;", "inside a loop"),
        ("if (n == 0) { return 1; } keep(q); H(q); return 0;", "moved"),
    ] {
        err(&in_function(body), needle);
    }
}

#[test]
fn storing_in_a_tuple_moves() {
    err(
        &main_with("qubit a = |0>; let t: (qubit, int) = (a, 1); H(a);"),
        "moved",
    );
}

#[test]
fn register_elements_are_tracked_individually() {
    ok(&main_with(
        "qreg q[2] = |00>; let a: qubit = q[0]; H(q[1]);",
    ));
    err(
        &main_with("qreg q[2] = |00>; let a: qubit = q[0]; H(q[0]);"),
        "moved",
    );
    // using the whole register after moving one element overlaps
    err(
        &main_with("qreg q[2] = |00>; let a: qubit = q[0]; H(q);"),
        "moved",
    );
}

#[test]
fn classical_values_are_freely_copyable() {
    ok(&main_with(
        "let x: int = 1; let y: int = x; let z: int = x + y;",
    ));
}

// --- measurement consumes ---------------------------------------------------

#[test]
fn use_after_measurement() {
    ok(&main_with("qubit q = |0>; H(q); let r: cbit = measure(q);"));
    err(
        &main_with("qubit q = |0>; let r: cbit = measure(q); H(q);"),
        "used after measurement",
    );
}

#[test]
fn double_measurement() {
    err(
        &main_with("qubit q = |0>; let r: cbit = measure(q); let s: cbit = measure(q);"),
        "measured twice",
    );
}

#[test]
fn moving_after_measurement() {
    err(
        &main_with("qubit q = |0>; let r: cbit = measure(q); let p: qubit = q;"),
        "after measurement",
    );
}

#[test]
fn measuring_one_element_leaves_others_usable() {
    ok(&main_with(
        "qreg q[2] = |00>; let r: cbit = measure(q[0]); H(q[1]);",
    ));
    err(
        &main_with("qreg q[2] = |00>; let r: cbit = measure(q[0]); H(q);"),
        "used after measurement",
    );
}

#[test]
fn struct_field_measurement() {
    let prelude = "struct Node { id: int, q: qubit, };";
    // Measuring the qubit field leaves the classical field usable.
    ok(&format!(
        "{} fn main() -> int {{ let n: Node = Node {{ id: 1, q: |0> }}; let r: cbit = measure(n.q); let i: int = n.id; return 0; }}",
        prelude
    ));
    err(
        &format!(
            "{} fn main() -> int {{ let n: Node = Node {{ id: 1, q: |0> }}; let r: cbit = measure(n.q); H(n.q); return 0; }}",
            prelude
        ),
        "used after measurement",
    );
}

// --- distinct operands ------------------------------------------------------

#[test]
fn gate_operands_must_be_distinct() {
    ok(&main_with("qubit a = |0>; qubit b = |0>; CNOT(a, b);"));
    err(
        &main_with("qubit a = |0>; CNOT(a, a);"),
        "passed more than once",
    );
    err(
        &main_with("qreg q[2] = |00>; SWAP(q[1], q[1]);"),
        "passed more than once",
    );
}

#[test]
fn duplicate_operands_via_loop_index_caught_after_unrolling() {
    // `q[i]` is not a literal index, so the AST checker cannot decide; the
    // lowering step rejects it once `i` is known.
    err(
        &main_with("qreg q[2] = |00>; let i: int = 1; CNOT(q[i], q[1]);"),
        "passed more than once",
    );
}

// --- branches ---------------------------------------------------------------

#[test]
fn measured_in_one_branch_counts_as_consumed() {
    err(
        &main_with("qubit q = |0>; let b: bool = true; if (b) { let r: cbit = measure(q); } H(q);"),
        "may have been measured",
    );
}

#[test]
fn measured_in_both_branches_is_definitely_consumed() {
    err(
        &main_with(
            "qubit q = |0>; let b: bool = true; if (b) { let r: cbit = measure(q); } else { let s: cbit = measure(q); } X(q);",
        ),
        "used after measurement",
    );
}

#[test]
fn branches_start_from_the_same_state() {
    // Measuring in the `then` branch must not affect the `else` branch.
    ok(&main_with(
        "qubit q = |0>; let b: bool = true; if (b) { let r: cbit = measure(q); } else { H(q); let s: cbit = measure(q); }",
    ));
}

// --- loops ------------------------------------------------------------------

#[test]
fn consumed_in_either_branch_of_a_measured_if_counts() {
    let program = |consume: &str, index: &str| {
        format!(
            "fn keep(q: qubit) -> () {{ return; }}\n{}",
            main_with(&format!(
                "qreg q[3] = |000>; let i: int = 1; let r: cbit = measure(q[0]); {} H(q[{}]);",
                consume, index
            ))
        )
    };
    // A computed index is followed during lowering, a literal one before it.
    for index in ["1", "i"] {
        for (operation, error) in [
            ("let s: cbit = measure(Q);", "measured"),
            ("keep(Q);", "Use of moved quantum value"),
        ] {
            let operation = operation.replace('Q', &format!("q[{}]", index));
            for consume in [
                format!("if (r == 1) {{ {} }}", operation),
                format!("if (r == 1) {{ X(q[2]); }} else {{ {} }}", operation),
                format!("if (r == 1) {{ {0} }} else {{ {0} }}", operation),
                format!("if (r == 1) {{ if (r == 0) {{ {} }} }}", operation),
            ] {
                err(&program(&consume, index), error);
            }
        }
    }
    // Each branch can consume the same qubit, and other qubits stay usable.
    let both = "if (r == 1) { keep(q[i]); } else { keep(q[i]); }";
    ok(&program(both, "2"));
}

#[test]
fn consuming_an_outer_qubit_in_a_loop_is_rejected() {
    err(
        &main_with("qubit q = |0>; for i in range(0, 2) { let r: cbit = measure(q); }"),
        "inside a loop",
    );
    err(
        &main_with(
            "qubit q = |0>; let mut i: int = 0; while (i < 1) { let p: qubit = q; i += 1; }",
        ),
        "inside a loop",
    );
}

#[test]
fn qubits_declared_inside_a_loop_are_fresh_each_iteration() {
    ok(&main_with(
        "for i in range(0, 3) { qubit t = |0>; H(t); let r: cbit = measure(t); }",
    ));
}

#[test]
fn indexed_measurement_in_loop_is_allowed() {
    ok(&main_with(
        "qreg q[3] = |000>; for i in range(0, 3) { let r: cbit = measure(q[i]); }",
    ));
}

#[test]
fn repeated_indexed_measurement_caught_by_ir_verifier() {
    let errors = err(
        &main_with(
            "qreg q[2] = |00>;
             for i in range(0, 2) { let a: cbit = measure(q[i]); }
             for i in range(0, 2) { let b: cbit = measure(q[i]); }",
        ),
        "measured more than once",
    );
    // IR-level diagnostics carry the source location and the source name.
    assert_eq!(
        errors[0],
        "IR verification error at line 4:51: Qubit q[0] (q0) is measured more than once (first measured at line 3:51)\n  hint: Measurement consumes a qubit; use the first result again instead"
    );
}

#[test]
fn gate_after_indexed_measurement_caught_by_ir_verifier() {
    let stmts = "qreg q[2] = |00>; for i in range(0, 2) { let a: cbit = measure(q[i]); } let k: int = 0; H(q[k]);";
    let errors = err(&main_with(stmts), "after it was measured");
    let h_col = stmts.find("H(q[k])").unwrap() + 1;
    let m_col = stmts.find("measure").unwrap() + 1;
    assert_eq!(
        errors[0],
        format!(
            "IR verification error at line 2:{}: Qubit q[0] (q0) is used by gate H after it was measured (measured at line 2:{})\n  hint: Measurement consumes the qubit. Do this before measuring, or use a new qubit",
            h_col, m_col
        )
    );
}

// --- gates without effect ---------------------------------------------------

/// The functions, and a `main` that does nothing.
fn functions(source: &str) -> String {
    format!("{source} fn main() -> int {{ return 0; }}")
}

const DROPPED: &str = "is dropped, so its gates have no effect";

#[test]
fn gates_on_a_dropped_qubit_are_an_error() {
    // Regression: a qubit could be put into superposition and dropped without a word.
    let errors = err(&functions("fn f() { qubit q = |0>; H(q); }"), DROPPED);
    assert_eq!(
        errors,
        ["Semantic error at line 1:10: Qubit 'q' is dropped, so its gates have no effect (last gate at line 1)\n  hint: Measure it, return it, or remove its gates"]
    );
    for body in [
        "qreg q[2] = |00>; H(q[0]); CNOT(q[0], q[1]);",
        "qreg q[3] = |000>; for i in range(0, 3) { H(q[i]); }",
        "qubit a = |0>; let b: qubit = a; H(b);",
        "qubit a = |0>; let b: qubit = H(a);",
        "qubit a = |0>; qubit b = |0>; H(a); let both: (qubit, qubit) = (a, b);",
        // The other qubit is measured, but nothing connects the two.
        "qubit a = |0>; qubit b = |0>; H(a); H(b); let r: cbit = measure(b);",
    ] {
        err(&functions(&format!("fn f() {{ {body} }}")), DROPPED);
    }
    err(&functions("fn f(q: qubit) { H(q); }"), DROPPED);
    err(
        &functions("fn f(q: qubit) -> qubit { qubit h = |0>; H(h); X(q); return q; }"),
        "Qubit 'h' is dropped",
    );
}

#[test]
fn one_error_for_qubits_that_are_dropped_together() {
    let bell = "fn f() { qubit a = |0>; qubit b = |0>; H(a); CNOT(a, b); }";
    assert_eq!(err(&functions(bell), DROPPED).len(), 1);
}

#[test]
fn a_dropped_qubit_that_reaches_a_result_is_allowed() {
    for f in [
        // No gates, so nothing is lost.
        "fn f(q: qubit) { return; }",
        "fn f() { qubit q = |0>; }",
        "fn f() { qubit q = |0>; H(q); let r: cbit = measure(q); }",
        "fn f() -> qubit { qubit q = |0>; H(q); return q; }",
        "fn f() -> (qubit, int) { qubit q = |0>; H(q); let both: (qubit, int) = (q, 1); return both; }",
        // A helper that passes its phase on, as in Deutsch-Jozsa.
        "fn f(q: qubit) -> qubit { qubit h = |1>; H(h); CNOT(q, h); return q; }",
        // The connection comes after the helper's last gate of its own, or through a third qubit.
        "fn f(q: qubit) -> qubit { qubit a = |0>; qubit b = |0>; H(a); CNOT(a, b); CNOT(b, q); return q; }",
        "fn f() -> cbit { qreg q[2] = |00>; H(q); return measure(q[0]); }",
        "fn f(n: int) { qubit q = |0>; H(q); if (n == 1) { let r: cbit = measure(q); } }",
        "fn f() -> int { qubit q = |0>; H(q); if (measure(q) == 1) { return 1; } return 0; }",
    ] {
        ok(&functions(f));
    }
}

#[test]
fn a_qubit_given_to_a_function_counts_as_used() {
    for f in [
        "fn g(a: qubit, b: qubit) -> qubit { let r: cbit = measure(a); return b; }
         fn f() { qubit a = |0>; qubit b = |0>; H(a); let c: qubit = g(a, b); }",
        "fn g(a: qubit) -> int { let r: cbit = measure(a); return 1; }
         fn f() -> cbit { qreg q[2] = |00>; qubit p = |0>; H(p); X(q[g(p)]); return measure(q[1]); }",
        // A limit of the check: `g` ignores the qubit.
        "fn g(a: qubit) { return; } fn f() { qubit q = |0>; H(q); g(q); }",
    ] {
        ok(&functions(f));
    }
    // Gates after the call are looked at on their own.
    err(
        &functions(
            "fn g(a: qubit) -> qubit { return a; } fn f() { qubit a = |0>; let b: qubit = g(a); H(b); }",
        ),
        "Qubit 'b' is dropped",
    );
}

#[test]
fn main_may_end_without_measuring() {
    ok(&main_with("qubit q = |0>; H(q);"));
}

/// Without a returned qubit or bit, a promise is about what is left in the parameters.
#[test]
fn a_promise_about_parameters_uses_them() {
    let bell = "{ H(a); CNOT(a, b); }";
    let given = "given 00 expect 00: 50%, 11: 50%";
    for f in [
        format!("fn f(a: qubit, b: qubit) {given} {bell}"),
        format!("fn f(a: qubit, b: qubit) -> int {given} {{ H(a); CNOT(a, b); return 1; }}"),
        format!("fn g(a: qubit, b: qubit) {bell} fn f(a: qubit, b: qubit) expect same as g {bell}"),
        format!("fn g(a: qubit, b: qubit) {bell} fn f(a: qubit, b: qubit) {given} {{ g(a, b); }}"),
    ] {
        ok(&functions(&f));
    }
    for f in [
        format!("fn f(a: qubit, b: qubit) {bell}"),
        // The promise is about the returned qubit, not about `b`.
        "fn f(a: qubit, b: qubit) -> qubit given 00 expect |0> { H(b); return a; }".to_string(),
        "fn f(a: qubit) given 0 expect |0> { qubit h = |0>; H(h); }".to_string(),
    ] {
        err(&functions(&f), DROPPED);
    }
}
