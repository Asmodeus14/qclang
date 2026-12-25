// A function's body acts on the caller's qubits, once per call.
fn turn(q: qubit, angle: float) -> qubit {
    RY(angle, q);
    return q;
}

fn read(q: qubit) -> cbit {
    return measure(q);
}

fn main() -> int {
    qubit a = |0>;
    qubit b = |1>;
    let a1: qubit = turn(a, 0.6);
    let a2: qubit = turn(a1, 0.5);
    let b1: qubit = turn(b, 0.9);
    CNOT(a2, b1);
    let ra: cbit = read(a2);
    let rb: cbit = read(b1);
    return 0;
}
