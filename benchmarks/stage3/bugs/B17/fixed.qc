// B17. A classical `if` on a qubit instead of a control (fixed)

// Flips t if a and b are 1
fn ccx(a: qubit, b: qubit, t: qubit) -> (qubit, qubit, qubit) {
    H(t);
    CNOT(b, t);
    RZ(-0.7853981633974483, t);
    CNOT(a, t);
    RZ(0.7853981633974483, t);
    CNOT(b, t);
    RZ(-0.7853981633974483, t);
    CNOT(a, t);
    RZ(0.7853981633974483, t);
    H(t);
    RZ(0.7853981633974483, b);
    CNOT(a, b);
    RZ(0.7853981633974483, a);
    RZ(-0.7853981633974483, b);
    CNOT(a, b);
    return (a, b, t);
}

// Adds 1 to the number q0 q1 if both coins are 1
fn step(q0: qubit, q1: qubit, s0: qubit, s1: qubit) -> (qubit, qubit, qubit, qubit) {
    qubit h = |0>;
    let r1: (qubit, qubit, qubit) = ccx(s0, s1, h);
    let r2: (qubit, qubit, qubit) = ccx(q1, r1.2, q0);
    let r3: (qubit, qubit, qubit) = ccx(r1.0, r1.1, r2.1);
    let r4: (qubit, qubit, qubit) = ccx(r3.0, r3.1, r2.0);
    return (r2.2, r4.2, r4.0, r4.1);
}

fn main() -> int {
    qubit q0 = |0>;
    qubit q1 = |1>;
    qubit s0 = |1>;
    qubit s1 = |1>;
    let r: (qubit, qubit, qubit, qubit) = step(q0, q1, s0, s1);
    let c0: cbit = measure(r.0);
    let c1: cbit = measure(r.1);
    let c2: cbit = measure(r.2);
    let c3: cbit = measure(r.3);
    return 0;
}
