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
    const ONE: [&str; 6] = ["H", "X", "Y", "Z", "S", "T"];
    let mut s = format!("qreg q[{}] = |{}>;\n", n, "0".repeat(n));
    let mut last: Option<String> = None;
    for _ in 0..gates {
        // repeat the previous gate 30% of the time to create cancellations
        let stmt = match (&last, rng.next(10)) {
            (Some(prev), 0..=2) => prev.clone(),
            _ => match rng.next(4) {
                0 => {
                    let a = rng.next(n);
                    let b = (a + 1 + rng.next(n - 1)) % n;
                    format!("CNOT(q[{}], q[{}]);", a, b)
                }
                1 => format!(
                    "RZ({}, q[{}]);",
                    rng.next(7) as f64 * 0.5 - 1.5,
                    rng.next(n)
                ),
                _ => format!("{}(q[{}]);", ONE[rng.next(ONE.len())], rng.next(n)),
            },
        };
        s.push_str(&stmt);
        s.push('\n');
        last = Some(stmt);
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
    for _ in 0..200 {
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
    for _ in 0..200 {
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
