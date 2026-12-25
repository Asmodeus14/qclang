// B18. The Grover oracle marks two answers instead of one (buggy)

// Flips q[t] if q[a] and q[b] are 1
fn ccx(q: qreg[3], a: int, b: int, t: int) -> qreg[3] {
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

// Flips the phase of 101
fn oracle(q: qreg[3]) -> qreg[3] {
    // CZ on q[0] and q[2]
    H(q[2]);
    CNOT(q[0], q[2]);   // bug: also flips 111
    H(q[2]);
    return q;
}

fn diffuser(q: qreg[3]) -> qreg[3] {
    H(q);
    X(q);
    H(q[2]);
    let q1: qreg[3] = ccx(q, 0, 1, 2);
    H(q1[2]);
    X(q1);
    H(q1);
    return q1;
}

fn search() -> (cbit, cbit, cbit)
    // test:begin
    expect 000: 0.8%, 001: 0.8%, 010: 0.8%, 011: 0.8%, 100: 0.8%, 101: 94.5%, 110: 0.8%, 111: 0.8%
    // test:end
{
    qreg q[3] = |000>;
    H(q);
    let q1: qreg[3] = oracle(q);
    let q2: qreg[3] = diffuser(q1);
    let q3: qreg[3] = oracle(q2);
    let q4: qreg[3] = diffuser(q3);
    return (measure(q4[0]), measure(q4[1]), measure(q4[2]));
}

fn main() -> int {
    let c: (cbit, cbit, cbit) = search();
    return 0;
}
