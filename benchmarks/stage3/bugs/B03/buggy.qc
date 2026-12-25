// B03. Scratch qubits are reset while still entangled (buggy)

// Flips q[t] if q[a] and q[b] are 1
fn ccx(q: qreg[15], a: int, b: int, t: int) -> qreg[15] {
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

// Flips the phase of the solutions: (s0 and s1) or (s1 and not s2 and s3).
// q: 0-3 search, 4 phase qubit, scratch from a
fn oracle(q: qreg[15], a: int) -> qreg[15] {
    X(q[2]);
    let q1: qreg[15] = ccx(q, 1, 2, a);
    let q2: qreg[15] = ccx(q1, 3, a, a + 1);
    X(q2[2]);
    let q3: qreg[15] = ccx(q2, 0, 1, a + 2);
    X(q3[a + 1]);
    X(q3[a + 2]);
    let q4: qreg[15] = ccx(q3, a + 1, a + 2, 4);
    X(q4[4]);
    // bug: the scratch qubits are left entangled, and the next step takes new ones
    return q4;
}

fn diffuser(q: qreg[15], a: int) -> qreg[15] {
    for i in range(0, 4) {
        H(q[i]);
        X(q[i]);
    }
    let q1: qreg[15] = ccx(q, 0, 1, a);
    let q2: qreg[15] = ccx(q1, 2, a, a + 1);
    let q3: qreg[15] = ccx(q2, 3, a + 1, 4);
    for i in range(0, 4) {
        X(q3[i]);
        H(q3[i]);
    }
    X(q3[4]);
    // bug: as in the oracle
    return q3;
}

fn search() -> (cbit, cbit, cbit, cbit)
    // test:begin
    expect 0000: 8.81%, 0001: 8.81%, 0010: 8.81%, 0011: 8.81%, 0100: 8.81%, 0101: 0.61%,
        0110: 8.81%, 0111: 8.81%, 1000: 8.81%, 1001: 8.81%, 1010: 8.81%, 1011: 8.81%, 1100: 0.61%,
        1101: 0.61%, 1110: 0.61%, 1111: 0.61%
    // test:end
{
    qreg q[15] = |000000000000000>;
    X(q[4]);
    for i in range(0, 4) {
        H(q[i]);
    }
    H(q[4]);
    let q1: qreg[15] = oracle(q, 5);
    let q2: qreg[15] = diffuser(q1, 8);
    let q3: qreg[15] = oracle(q2, 10);
    let q4: qreg[15] = diffuser(q3, 13);
    return (measure(q4[0]), measure(q4[1]), measure(q4[2]), measure(q4[3]));
}

fn main() -> int {
    let c: (cbit, cbit, cbit, cbit) = search();
    return 0;
}
