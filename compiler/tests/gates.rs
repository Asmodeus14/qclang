//! Every gate against its matrix, in all three simulators, and the rules for its operands.
mod common;
use common::statevector::{run, C};
use common::{body, compile, err, main_with, ok};
use qclang_compiler::simulator::Simulator;
use qclang_compiler::statevector::simulate;
use qclang_compiler::Compiler;
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_4};

/// The angle of every gate in [`matrices`] that has one.
const ANGLE: f64 = 0.7;

/// Name, number of qubits, matrix. As in a book: the first operand is the digit on the left, so the
/// rows and columns are |00>, |01>, |10>, |11>.
fn matrices() -> Vec<(&'static str, usize, Vec<Vec<C>>)> {
    let c = |re: f64, im: f64| C::new(re, im);
    let (o, l, i) = (c(0.0, 0.0), c(1.0, 0.0), c(0.0, 1.0));
    let h = c(FRAC_1_SQRT_2, 0.0);
    let phase = |angle: f64| c(angle.cos(), angle.sin());
    let (cos, sin) = (c((ANGLE / 2.0).cos(), 0.0), c((ANGLE / 2.0).sin(), 0.0));
    let (plus, minus) = (c(0.5, 0.5), c(0.5, -0.5));
    let one = |a, b, c, d| vec![vec![a, b], vec![c, d]];
    // The control is the digit on the left, so the matrix is in the lower right corner.
    let two = |a, b, c, d| {
        vec![
            vec![l, o, o, o],
            vec![o, l, o, o],
            vec![o, o, a, b],
            vec![o, o, c, d],
        ]
    };
    // The identity, but with two labels exchanged.
    let exchange = |n: usize, a: usize, b: usize| {
        let image = |label| match label {
            _ if label == a => b,
            _ if label == b => a,
            _ => label,
        };
        let mut rows = vec![vec![o; 1 << n]; 1 << n];
        for k in 0..1 << n {
            rows[image(k)][k] = l;
        }
        rows
    };
    vec![
        ("H", 1, one(h, h, h, -h)),
        ("X", 1, one(o, l, l, o)),
        ("Y", 1, one(o, -i, i, o)),
        ("Z", 1, one(l, o, o, -l)),
        ("S", 1, one(l, o, o, i)),
        ("Sdg", 1, one(l, o, o, -i)),
        ("T", 1, one(l, o, o, phase(FRAC_PI_4))),
        ("Tdg", 1, one(l, o, o, phase(-FRAC_PI_4))),
        ("SX", 1, one(plus, minus, minus, plus)),
        ("P", 1, one(l, o, o, phase(ANGLE))),
        ("RX", 1, one(cos, -i * sin, -i * sin, cos)),
        ("RY", 1, one(cos, -sin, sin, cos)),
        ("RZ", 1, one(phase(-ANGLE / 2.0), o, o, phase(ANGLE / 2.0))),
        ("CNOT", 2, two(o, l, l, o)),
        ("CY", 2, two(o, -i, i, o)),
        ("CZ", 2, two(l, o, o, -l)),
        ("CH", 2, two(h, h, h, -h)),
        ("CP", 2, two(l, o, o, phase(ANGLE))),
        ("CRX", 2, two(cos, -i * sin, -i * sin, cos)),
        ("CRY", 2, two(cos, -sin, sin, cos)),
        ("CRZ", 2, two(phase(-ANGLE / 2.0), o, o, phase(ANGLE / 2.0))),
        ("SWAP", 2, exchange(2, 0b01, 0b10)),
        ("CCX", 3, exchange(3, 0b110, 0b111)),
        ("CSWAP", 3, exchange(3, 0b101, 0b110)),
    ]
}

fn has_angle(gate: &str) -> bool {
    matches!(
        gate,
        "P" | "RX" | "RY" | "RZ" | "CP" | "CRX" | "CRY" | "CRZ"
    )
}

/// `CRX(0.7, a, b);` for the operands `a` and `b`.
fn apply(gate: &str, operands: &[String]) -> String {
    let angle = has_angle(gate).then(|| ANGLE.to_string());
    let args: Vec<String> = angle.into_iter().chain(operands.iter().cloned()).collect();
    format!("{}({});", gate, args.join(", "))
}

fn on_register(gate: &str, qubits: &[usize]) -> String {
    let operands: Vec<String> = qubits.iter().map(|q| format!("q[{}]", q)).collect();
    apply(gate, &operands)
}

/// The final state of a circuit without measurements, by label with `q[0]` on the left: from the
/// simulator for promises, the simulator for `qclang run`, and the emitted OpenQASM text.
fn states(src: &str) -> [Vec<C>; 3] {
    let compiled = Compiler::compile_with_stats(src, false).unwrap_or_else(|e| panic!("{:?}", e));
    let branches = simulate(&compiled.ir).unwrap();
    assert_eq!(branches.len(), 1);
    let (_, exact) = branches[0].remaining();
    let exact = exact.iter().map(|a| C::new(a.re, a.im)).collect();

    let mut shots = Simulator::new();
    shots.execute(&compiled.ir).unwrap();
    // These two have `q[0]` in the lowest bit of the index.
    let from_left = |state: &[C]| {
        let bits = state.len().trailing_zeros();
        let index = |label: usize| label.reverse_bits() >> (usize::BITS - bits);
        (0..state.len()).map(|label| state[index(label)]).collect()
    };
    [
        exact,
        from_left(shots.state()),
        from_left(&run(&compiled.qasm).state),
    ]
}

fn close(a: &[C], b: &[C]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).norm() < 1e-9)
}

#[test]
fn every_gate_has_its_matrix_in_every_simulator() {
    for (gate, n, matrix) in matrices() {
        for input in 0..1 << n {
            let operands: Vec<usize> = (0..n).collect();
            let src = main_with(&format!(
                "qreg q[{n}] = |{input:0n$b}>; {}",
                on_register(gate, &operands)
            ));
            let column: Vec<C> = matrix.iter().map(|row| row[input]).collect();
            for (state, simulator) in states(&src).iter().zip(["exact", "shots", "text"]) {
                assert!(
                    close(state, &column),
                    "{gate} on |{input:0n$b}> in the simulator '{simulator}'\nexpected {column:?}\nactual   {state:?}"
                );
            }
        }
    }
}

/// Operands in any order, next to other qubits, on states with phases.
#[test]
fn the_simulators_agree_on_random_circuits() {
    let mut seed = 0x5eed_0003u64;
    let mut random = |below: usize| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize % below
    };
    let gates = matrices();
    let mut used = vec![0; gates.len()];
    for _ in 0..150 {
        let n = 3 + random(3);
        let mut src = format!("qreg q[{}] = |{}>; H(q);\n", n, "0".repeat(n));
        for _ in 0..25 {
            let kind = random(gates.len());
            used[kind] += 1;
            let mut qubits: Vec<usize> = (0..n).collect();
            for k in 0..n {
                qubits.swap(k, k + random(n - k));
            }
            src += &on_register(gates[kind].0, &qubits[..gates[kind].1]);
            src += "\n";
        }
        let src = main_with(&src);
        let [exact, shots, text] = states(&src);
        assert!(close(&exact, &text), "exact and text differ for\n{}", src);
        assert!(close(&shots, &text), "shots and text differ for\n{}", src);
    }
    assert!(used.iter().all(|n| *n > 50), "{:?}", used);
}

/// Every new gate built from older ones, compared by the compiler for every input.
#[test]
fn promises_hold_for_the_known_decompositions() {
    let pi = std::f64::consts::PI;
    let equal = |how: &str, qubits: &[&str], gates: &str, same: &str| {
        let params: Vec<String> = qubits.iter().map(|q| format!("{}: qubit", q)).collect();
        let (params, names) = (params.join(", "), qubits.join(", "));
        let (returns, value) = match qubits {
            [_] => ("qubit".to_string(), names),
            _ => (
                format!("({})", vec!["qubit"; qubits.len()].join(", ")),
                format!("({})", names),
            ),
        };
        format!(
            "fn built({params}) -> {returns} {{ {same} return {value}; }}
             fn gate({params}) -> {returns} given any expect {how} as built {{ {gates} return {value}; }}
             fn main() -> int {{ return 0; }}"
        )
    };
    let exactly = "exactly same";
    let (a, ab, abc) = (&["a"][..], &["a", "b"][..], &["a", "b", "c"][..]);
    for (how, qubits, gates, built) in [
        (exactly, a, "Sdg(a);", "S(a); Z(a);".to_string()),
        (exactly, a, "Tdg(a);", "T(a); S(a); Z(a);".to_string()),
        (exactly, a, "SX(a);", "H(a); S(a); H(a);".to_string()),
        (exactly, a, "SX(a); SX(a);", "X(a);".to_string()),
        (
            exactly,
            a,
            &format!("P({}, a);", pi / 4.0),
            "T(a);".to_string(),
        ),
        ("same", a, "P(0.7, a);", "RZ(0.7, a);".to_string()),
        (
            exactly,
            ab,
            "CZ(a, b);",
            "H(b); CNOT(a, b); H(b);".to_string(),
        ),
        (exactly, ab, "CZ(a, b);", "CZ(b, a);".to_string()),
        (
            exactly,
            ab,
            "CY(a, b);",
            "S(b); Z(b); CNOT(a, b); S(b);".to_string(),
        ),
        (
            exactly,
            ab,
            "CH(a, b);",
            format!(
                "RY({}, b); H(b); CNOT(a, b); H(b); RY({}, b);",
                -pi / 4.0,
                pi / 4.0
            ),
        ),
        (
            "same",
            ab,
            "CP(0.7, a, b);",
            "RZ(0.35, a); RZ(0.35, b); CNOT(a, b); RZ(-0.35, b); CNOT(a, b);".to_string(),
        ),
        (
            exactly,
            ab,
            "CRZ(0.7, a, b);",
            "RZ(0.35, b); CNOT(a, b); RZ(-0.35, b); CNOT(a, b);".to_string(),
        ),
        (
            exactly,
            ab,
            "CRY(0.7, a, b);",
            "RY(0.35, b); CNOT(a, b); RY(-0.35, b); CNOT(a, b);".to_string(),
        ),
        (
            exactly,
            ab,
            "CRX(0.7, a, b);",
            "H(b); RZ(0.35, b); CNOT(a, b); RZ(-0.35, b); CNOT(a, b); H(b);".to_string(),
        ),
        (
            exactly,
            abc,
            "CCX(a, b, c);",
            "H(c); CNOT(b, c); Tdg(c); CNOT(a, c); T(c); CNOT(b, c); Tdg(c); CNOT(a, c);
             T(b); T(c); H(c); CNOT(a, b); T(a); Tdg(b); CNOT(a, b);"
                .to_string(),
        ),
        (
            exactly,
            abc,
            "CSWAP(a, b, c);",
            "CNOT(c, b); CCX(a, b, c); CNOT(c, b);".to_string(),
        ),
    ] {
        ok(&equal(how, qubits, gates, &built));
    }

    // Mistakes that percentages would not show.
    for (gates, built) in [
        ("CRZ(0.7, a, b);", "CP(0.7, a, b);"),
        ("CRX(0.7, a, b);", "CRX(0.7, b, a);"),
        ("CRX(0.7, a, b);", "CRX(-0.7, a, b);"),
        ("CZ(a, b);", "CP(3.0, a, b);"),
        ("Sdg(a); H(b);", "S(a); H(b);"),
        ("SX(a); H(b);", "RX(-1.5707963267948966, a); H(b);"),
    ] {
        err(
            &equal("same", ab, gates, built),
            "does not do what it promises",
        );
    }
}

/// `CRX(q[0], q[0])` and so on, with literal indices and with ones that only unrolling shows.
#[test]
fn no_gate_takes_the_same_qubit_twice() {
    let mut checked = 0;
    for (gate, n, _) in matrices() {
        for first in 0..n {
            for second in first + 1..n {
                let mut qubits: Vec<usize> = (0..n).collect();
                qubits[second] = first;
                let literal = on_register(gate, &qubits);
                let name = format!("passed more than once to gate {}", gate);
                err(
                    &main_with(&format!("qreg q[3] = |000>; {}", literal)),
                    &name,
                );
                let single: Vec<String> =
                    qubits.iter().map(|q| ["a", "b", "c"][*q].into()).collect();
                err(
                    &main_with(&format!(
                        "qubit a = |0>; qubit b = |0>; qubit c = |0>; {}",
                        apply(gate, &single)
                    )),
                    &name,
                );

                let mut operands: Vec<String> =
                    qubits.iter().map(|q| format!("q[{}]", q)).collect();
                operands[second] = "q[i]".to_string();
                err(
                    &main_with(&format!(
                        "qreg q[3] = |000>; for i in range({}, {}) {{ {} }}",
                        first,
                        first + 1,
                        apply(gate, &operands)
                    )),
                    "is passed more than once to one gate",
                );
                checked += 1;
            }
        }
    }
    // One pair for each of the 9 gates on two qubits, three for CCX and CSWAP.
    assert_eq!(checked, 9 + 2 * 3);
}

#[test]
fn a_missing_or_extra_operand_is_an_error() {
    for (gate, n, _) in matrices() {
        for count in [n - 1, n + 1] {
            let qubits: Vec<usize> = (0..count).collect();
            let message = match (has_angle(gate), n) {
                (true, _) => format!("{} gate expects {} arguments (angle", gate, n + 1),
                (false, 1) => format!("Gate {} expects 1 qubit argument,", gate),
                (false, _) => format!("Gate {} expects {} qubit arguments,", gate, n),
            };
            err(
                &main_with(&format!(
                    "qreg q[4] = |0000>; {}",
                    on_register(gate, &qubits)
                )),
                &message,
            );
        }
        if has_angle(gate) {
            let qubits = ["q[0]", "q[1]"][..n].join(", ");
            for angle in ["true", "q[2]", "\"pi\""] {
                err(
                    &main_with(&format!("qreg q[3] = |000>; {gate}({angle}, {qubits});")),
                    "must be a number",
                );
            }
            ok(&main_with(&format!(
                "qreg q[3] = |000>; let half: float = 0.5; {gate}(half * 2.0, {qubits}); {gate}(1, {qubits});"
            )));
        }
    }
}

#[test]
fn only_gates_on_one_qubit_take_a_whole_register() {
    for (gate, n, _) in matrices() {
        let call = apply(
            gate,
            &["q".to_string(), "r".to_string(), "s".to_string()][..n],
        );
        let src = main_with(&format!(
            "qreg q[2] = |00>; qreg r[2] = |00>; qreg s[2] = |00>; {}",
            call
        ));
        if n == 1 {
            assert_eq!(body(&ok(&src)).len(), 2, "{}", gate);
        } else {
            err(&src, "whole register");
        }
    }
}

/// Programs from the time when QCLang had no `CCX` define it themselves. They keep their meaning.
#[test]
fn a_function_replaces_a_newer_gate_of_the_same_name() {
    // This `ccx` is not the gate: it does nothing but `X` on the last qubit.
    let own =
        "fn ccx(a: qubit, b: qubit, c: qubit) -> (qubit, qubit, qubit) { X(c); return (a, b, c); }";
    let main = main_with("qubit a = |0>; qubit b = |0>; qubit c = |0>; ccx(a, b, c);");
    for src in [format!("{}\n{}", own, main), format!("{}\n{}", main, own)] {
        assert_eq!(body(&ok(&src)), ["x q[2];"]);
    }
    assert_eq!(body(&ok(&main)), ["ccx q[0], q[1], q[2];"]);

    // `CCX` does not silently mean the gate then, because the reader could expect the function.
    let errors = err(
        &format!("{}\n{}", own, main.replace("ccx(", "CCX(")),
        "Function 'CCX' not found",
    );
    assert!(errors[0].contains("Did you mean 'ccx'?"), "{}", errors[0]);

    // The other gates are not affected, and a variable is not a function.
    let other = main_with("qubit cz = |0>; qubit p = |0>; CZ(cz, p); P(0.5, p);");
    assert_eq!(
        body(&ok(&format!("{}\n{}", own, other))),
        ["cz q[0], q[1];", "p(0.5) q[1];"]
    );
}

#[test]
fn the_names_of_the_older_gates_are_reserved() {
    for (gate, ..) in matrices() {
        let old = [
            "H", "X", "Y", "Z", "S", "T", "RX", "RY", "RZ", "CNOT", "SWAP",
        ]
        .contains(&gate);
        for name in [gate.to_string(), gate.to_lowercase()] {
            let src = format!(
                "fn {}(q: qubit) -> qubit {{ return q; }}\n{}",
                name,
                main_with("")
            );
            let result = compile(&src);
            assert_eq!(result.is_err(), old, "{}: {:?}", name, result);
        }
    }
}
