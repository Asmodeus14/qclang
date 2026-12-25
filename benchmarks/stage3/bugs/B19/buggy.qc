// B19. W state built with equal splits (buggy)

// Flips q[t] if q[a] and q[b] are 1
fn ccx(q: qreg[6], a: int, b: int, t: int) -> qreg[6] {
    H(q[t]);
    CNOT(q[b], q[t]);
    RZ(-0.7853981633974483, q[t]);
    CNOT(q[a], q[t]);
    RZ(0.7853981633974483, q[t]);
    CNOT(q[b], q[t]);
    RZ(-0.7853981633974483, q[t]);
    CNOT(q[a], q[t]);
    RZ(0.7853981633974483, q[t]);
    H(q[t]);
    RZ(0.7853981633974483, q[b]);
    CNOT(q[a], q[b]);
    RZ(0.7853981633974483, q[a]);
    RZ(-0.7853981633974483, q[b]);
    CNOT(q[a], q[b]);
    return q;
}

// Controlled H
fn ch(q: qreg[6], c: int, t: int) -> qreg[6] {
    RY(0.7853981633974483, q[t]);
    CNOT(q[c], q[t]);
    RY(-0.7853981633974483, q[t]);
    return q;
}

fn make_w() -> (qubit, qubit, qubit, qubit)
    // test:begin
    expect |1000> + |0100> + |0010> + |0001>
    // test:end
{
    // q[4] and q[5] are helpers: "q0, q1 are 0" and "q0, q1, q2 are 0"
    qreg q[6] = |000000>;
    H(q[0]);                              // bug: always splits off half
    X(q[0]);
    let q1: qreg[6] = ch(q, 0, 1);      // bug: the same here
    X(q1[1]);
    let q2: qreg[6] = ccx(q1, 0, 1, 4);
    let q3: qreg[6] = ch(q2, 4, 2);
    X(q3[2]);
    let q4: qreg[6] = ccx(q3, 4, 2, 5);
    CNOT(q4[5], q4[3]);
    let q5: qreg[6] = ccx(q4, 4, 2, 5);
    X(q5[2]);
    let q6: qreg[6] = ccx(q5, 0, 1, 4);
    X(q6[1]);
    X(q6[0]);
    return (q6[0], q6[1], q6[2], q6[3]);
}

fn main() -> int {
    let w: (qubit, qubit, qubit, qubit) = make_w();
    let c0: cbit = measure(w.0);
    let c1: cbit = measure(w.1);
    let c2: cbit = measure(w.2);
    let c3: cbit = measure(w.3);
    return 0;
}
