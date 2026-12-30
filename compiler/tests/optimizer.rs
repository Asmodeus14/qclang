//! Optimizer tests. Besides pass-specific checks, every optimization is
//! validated by *equivalence*: the emitted OpenQASM before and after `-O` is
//! simulated by an independent statevector simulator (tests/common).
mod common;
use common::statevector::{distributions_equal, run, states_equal};
use common::{body, compile, compile_opt, main_with};

#[test]
fn adjacent_inverse_pairs_cancel() {
    let qasm = compile_opt(&main_with(
        "qubit a = |0>; H(a); H(a); let r: cbit = measure(a);",
    ))
    .unwrap();
    assert_eq!(body(&qasm), vec!["c[0] = measure q[0];"]);
}

#[test]
fn nested_pairs_cancel_completely() {
    // Regression: H X X H used to leave H H behind.
    let qasm = compile_opt(&main_with(
        "qubit a = |0>; H(a); X(a); X(a); H(a); let r: cbit = measure(a);",
    ))
    .unwrap();
    assert_eq!(body(&qasm), vec!["c[0] = measure q[0];"]);
}

#[test]
fn cnot_pairs_cancel_only_with_identical_operands() {
    let src = main_with("qubit a = |0>; qubit b = |0>; H(a); CNOT(a, b); CNOT(b, a); let x: cbit = measure(a); let y: cbit = measure(b);");
    let qasm = compile_opt(&src).unwrap();
    assert_eq!(
        body(&qasm).iter().filter(|l| l.starts_with("cx")).count(),
        2
    );
}

/// What `-O` leaves of these gates on `q[0]`, `q[1]` and `q[2]`. Without a measurement, every qubit
/// counts as used, so only cancellation can remove something.
fn left_of(gates: &str) -> usize {
    let src = main_with(&format!("qreg q[3] = |000>; {}", gates));
    body(&compile_opt(&src).unwrap()).len()
}

#[test]
fn a_gate_cancels_with_its_inverse() {
    for (first, second) in [
        ("S(q[0]);", "Sdg(q[0]);"),
        ("T(q[0]);", "Tdg(q[0]);"),
        ("CNOT(q[0], q[1]);", "CNOT(q[0], q[1]);"),
        ("CY(q[0], q[1]);", "CY(q[0], q[1]);"),
        ("CZ(q[0], q[1]);", "CZ(q[0], q[1]);"),
        ("CH(q[0], q[1]);", "CH(q[0], q[1]);"),
        ("SWAP(q[0], q[1]);", "SWAP(q[0], q[1]);"),
        ("CCX(q[0], q[1], q[2]);", "CCX(q[0], q[1], q[2]);"),
        ("CSWAP(q[0], q[1], q[2]);", "CSWAP(q[0], q[1], q[2]);"),
    ] {
        assert_eq!(left_of(&format!("{first} {second}")), 0, "{first} {second}");
        assert_eq!(left_of(&format!("{second} {first}")), 0, "{second} {first}");
        assert_eq!(left_of(&format!("{first} H(q[0]); {second}")), 3, "{first}");
    }
}

#[test]
fn gates_that_are_not_inverse_stay() {
    for pair in [
        "S(q[0]); S(q[0]);",
        "Sdg(q[0]); Sdg(q[0]);",
        "T(q[0]); T(q[0]);",
        "S(q[0]); Tdg(q[0]);",
        "S(q[0]); Sdg(q[1]);",
        "SX(q[0]); SX(q[0]);",
        "P(0.5, q[0]); P(0.5, q[0]);",
        "CP(0.5, q[0], q[1]); CP(0.5, q[0], q[1]);",
        "CRX(0.5, q[0], q[1]); CRX(0.5, q[0], q[1]);",
        "CRY(0.5, q[0], q[1]); CRY(0.5, q[0], q[1]);",
        "CRZ(0.5, q[0], q[1]); CRZ(0.5, q[0], q[1]);",
        "CZ(q[0], q[1]); CZ(q[0], q[2]);",
        "CZ(q[0], q[1]); CY(q[0], q[1]);",
        "CY(q[0], q[1]); CY(q[1], q[0]);",
        "CH(q[0], q[1]); CH(q[1], q[0]);",
        "CCX(q[0], q[1], q[2]); CCX(q[0], q[2], q[1]);",
        "CSWAP(q[0], q[1], q[2]); CSWAP(q[1], q[0], q[2]);",
        "CCX(q[0], q[1], q[2]); CSWAP(q[0], q[1], q[2]);",
    ] {
        assert_eq!(left_of(pair), 2, "{pair}");
    }
}

/// `U` becomes `P`, `RY` and `P`, for which `-O` has no rule. Nothing is dropped, also with angle 0.
#[test]
fn the_three_gates_of_u_stay() {
    let u = "U(1.1, 0.4, -2.3, q[0]);";
    for (gates, left) in [
        (u, 3),
        ("U(0, 0, 0, q[0]);", 3),
        // Two times, the inverse, and `P` next to `P`.
        ("U(1.1, 0.4, -2.3, q[0]); U(1.1, 0.4, -2.3, q[0]);", 6),
        ("U(1.1, 0.4, -2.3, q[0]); U(-1.1, 2.3, -0.4, q[0]);", 6),
        ("P(0.5, q[0]); U(1.1, 0.4, -0.5, q[0]);", 4),
        // Gates that cancel around it, and next to it.
        ("H(q[0]); U(1.1, 0.4, -2.3, q[0]); H(q[0]);", 5),
        ("U(1.1, 0.4, -2.3, q[0]); H(q[0]); H(q[0]);", 3),
    ] {
        assert_eq!(left_of(gates), left, "{gates}");
    }
    // On a qubit that is never measured, all three go like any other gate.
    let src = main_with(&format!(
        "qreg q[2] = |00>; {u} H(q[1]); let r: cbit = measure(q[1]);"
    ));
    assert_eq!(
        body(&compile_opt(&src).unwrap()),
        ["h q[1];", "c[0] = measure q[1];"]
    );
    let src = src.replace("H(q[1]);", "CNOT(q[0], q[1]);");
    assert_eq!(body(&compile_opt(&src).unwrap()).len(), 5);
}

#[test]
fn gates_on_three_qubits_keep_their_partners_alive() {
    let src = |gate: &str| {
        main_with(&format!(
            "qreg q[4] = |0000>; H(q[0]); H(q[1]); X(q[2]); H(q[3]); {} let r: cbit = measure(q[2]);",
            gate
        ))
    };
    for (gate, line) in [
        ("CCX(q[0], q[1], q[2]);", "ccx q[0], q[1], q[2];"),
        ("CSWAP(q[0], q[1], q[2]);", "cswap q[0], q[1], q[2];"),
    ] {
        // Only `q[3]` is dead.
        assert_eq!(
            body(&compile_opt(&src(gate)).unwrap()),
            [
                "h q[0];",
                "h q[1];",
                "x q[2];",
                line,
                "c[0] = measure q[2];"
            ]
        );
    }
}

#[test]
fn non_adjacent_pairs_are_not_cancelled() {
    // H(a) H(b) H(a): the two H(a) are not adjacent in program order; the
    // simple pass does not commute gates, so nothing is removed.
    let src = main_with("qubit a = |0>; qubit b = |0>; H(a); H(b); H(a); let x: cbit = measure(a); let y: cbit = measure(b);");
    assert_eq!(body(&compile_opt(&src).unwrap()).len(), 5);
}

/// Compile with `-O` a program that first measures `a` into bit 0.
fn optimized_if(stmts: &str) -> String {
    let src = main_with(&format!(
        "qubit a = |0>; qubit b = |0>; H(a); let r: cbit = measure(a); {}",
        stmts
    ));
    body(&compile_opt(&src).unwrap())[2..].join(" ")
}

#[test]
fn gates_cancel_inside_a_branch_but_not_across_an_if() {
    let end = "let s: cbit = measure(b);";
    assert_eq!(
        optimized_if(&format!(
            "if (r == 1) {{ X(b); H(b); H(b); }} else {{ Z(b); Z(b); }} {}",
            end
        )),
        "if (c[0] == true) { x q[1]; } c[1] = measure q[1];"
    );
    assert_eq!(
        optimized_if(&format!("H(b); if (r == 1) {{ X(b); }} H(b); {}", end)),
        "h q[1]; if (c[0] == true) { x q[1]; } h q[1]; c[1] = measure q[1];"
    );
    // The two `H` meet once the empty `if` is gone.
    assert_eq!(
        optimized_if(&format!(
            "H(b); if (r == 1) {{ X(b); X(b); }} H(b); {}",
            end
        )),
        "c[1] = measure q[1];"
    );
}

#[test]
fn a_qubit_measured_only_in_a_branch_is_live() {
    assert_eq!(
        optimized_if("H(b); if (r == 1) { let s: cbit = measure(b); }"),
        "h q[1]; if (c[0] == true) { c[1] = measure q[1]; }"
    );
    assert_eq!(optimized_if("H(b); if (r == 1) { X(b); }"), "");
}

#[test]
fn measurements_are_never_removed() {
    let src = main_with("qreg q[3] = |000>; for i in range(0, 3) { let r: cbit = measure(q[i]); }");
    assert_eq!(body(&compile_opt(&src).unwrap()).len(), 3);
}

#[test]
fn dead_qubit_elimination_removes_unobservable_gates() {
    let src = main_with(
        "qubit a = |0>; qubit scratch = |0>; H(a); X(scratch); let r: cbit = measure(a);",
    );
    assert_eq!(
        body(&compile_opt(&src).unwrap()),
        vec!["h q[0];", "c[0] = measure q[0];"]
    );
}

#[test]
fn dead_qubit_elimination_keeps_entangled_partners() {
    // b is never measured, but it controls a CNOT onto a measured qubit.
    let src =
        main_with("qubit a = |0>; qubit b = |0>; H(b); CNOT(b, a); let r: cbit = measure(a);");
    assert_eq!(
        body(&compile_opt(&src).unwrap()),
        vec!["h q[1];", "cx q[1], q[0];", "c[0] = measure q[0];"]
    );
}

#[test]
fn circuits_without_measurement_keep_all_gates() {
    // Regression: -O used to delete every gate of a measurement-free circuit.
    let src = main_with("qubit a = |0>; H(a); T(a);");
    assert_eq!(
        body(&compile_opt(&src).unwrap()),
        vec!["h q[0];", "t q[0];"]
    );
}

#[test]
fn initial_state_is_preserved() {
    let src = main_with("qubit a = |1>; X(a); X(a); let r: cbit = measure(a);");
    assert_eq!(
        body(&compile_opt(&src).unwrap()),
        vec!["x q[0];", "c[0] = measure q[0];"]
    );
}

/// Deterministic pseudo-random generator (no external dependency).
struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

/// A random QCLang program over `n` qubits, biased towards cancellable pairs.
fn random_program(rng: &mut Lcg, n: usize, gates: usize, measure: &[usize]) -> String {
    const ONE: [&str; 9] = ["H", "X", "Y", "Z", "S", "Sdg", "T", "Tdg", "SX"];
    const TWO: [&str; 5] = ["CNOT", "CY", "CZ", "CH", "SWAP"];
    const TURN: [&str; 8] = ["P", "RX", "RY", "RZ", "CP", "CRX", "CRY", "CRZ"];
    let mut s = format!("qreg q[{}] = |{}>;\n", n, "0".repeat(n));
    // The start of the last statement and its qubits.
    let mut last: Option<(String, Vec<usize>)> = None;
    for _ in 0..gates {
        let (start, qubits) = match (last.take(), rng.next(10)) {
            // Repeat it, or its inverse, 30% of the time to create cancellations ...
            (Some((start, qubits)), 0..=2) => {
                let inverse = match (start.as_str(), rng.next(3)) {
                    ("S(", 1..) => "Sdg(",
                    ("Sdg(", 1..) => "S(",
                    ("T(", 1..) => "Tdg(",
                    ("Tdg(", 1..) => "T(",
                    (same, _) => same,
                };
                (inverse.to_string(), qubits)
            }
            // ... or with the qubits in another order, which often is not the inverse.
            (Some((start, mut qubits)), 3) => {
                qubits.rotate_left(1);
                (start, qubits)
            }
            _ => {
                let (start, count) = match rng.next(7) {
                    0 | 1 => (format!("{}(", TWO[rng.next(TWO.len())]), 2),
                    2 => {
                        let gate = TURN[rng.next(TURN.len())];
                        let angle = rng.next(7) as f64 * 0.5 - 1.5;
                        let count = if gate.starts_with('C') { 2 } else { 1 };
                        (format!("{}({}, ", gate, angle), count)
                    }
                    3 if n > 2 => (["CCX(", "CSWAP("][rng.next(2)].to_string(), 3),
                    4 => {
                        let [theta, phi, lambda] = [0; 3].map(|_| rng.next(7) as f64 * 0.5 - 1.5);
                        (format!("U({theta}, {phi}, {lambda}, "), 1)
                    }
                    _ => (format!("{}(", ONE[rng.next(ONE.len())]), 1),
                };
                let mut qubits: Vec<usize> = (0..n).collect();
                for k in 0..n {
                    qubits.swap(k, k + rng.next(n - k));
                }
                qubits.truncate(count);
                (start, qubits)
            }
        };
        let operands: Vec<String> = qubits.iter().map(|q| format!("q[{}]", q)).collect();
        s.push_str(&format!("{}{});\n", start, operands.join(", ")));
        last = Some((start, qubits));
    }
    for q in measure {
        s.push_str(&format!("let m{}: cbit = measure(q[{}]);\n", q, q));
    }
    main_with(&s)
}

#[test]
fn optimization_preserves_the_state_of_measurement_free_circuits() {
    let mut rng = Lcg(0x5eed_0001);
    let mut removed = 0;
    for _ in 0..400 {
        let n = 2 + rng.next(3);
        let gates = 4 + rng.next(20);
        let src = random_program(&mut rng, n, gates, &[]);
        let plain = run(&compile(&src).unwrap());
        let optimized = compile_opt(&src).unwrap();
        removed += body(&compile(&src).unwrap()).len() - body(&optimized).len();
        assert!(
            states_equal(&plain.state, &run(&optimized).state),
            "state changed by -O for:\n{}",
            src
        );
    }
    assert!(removed > 0, "the generator should exercise cancellation");
}

#[test]
fn optimization_preserves_measured_distributions() {
    let mut rng = Lcg(0x5eed_0002);
    let mut removed = 0;
    for _ in 0..400 {
        let n = 3 + rng.next(2);
        // measure a random non-empty subset, leaving some qubits dead
        let measured: Vec<usize> = (0..n).filter(|_| rng.next(2) == 0).collect();
        let measured = if measured.is_empty() {
            vec![0]
        } else {
            measured
        };
        let gates = 4 + rng.next(20);
        let src = random_program(&mut rng, n, gates, &measured);
        let plain = compile(&src).unwrap();
        let optimized = compile_opt(&src).unwrap();
        removed += body(&plain).len() - body(&optimized).len();
        assert!(
            distributions_equal(
                &run(&plain).measured_distribution(),
                &run(&optimized).measured_distribution()
            ),
            "measured distribution changed by -O for:\n{}",
            src
        );
    }
    assert!(removed > 0);
}
