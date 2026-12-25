// B03. Scratch qubits are reset while still entangled (fixed)

// Flips q[t] if q[a] and q[b] are 1
fn ccx(q: qreg[8], a: int, b: int, t: int) -> qreg[8] {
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
fn oracle(q: qreg[8], a: int) -> qreg[8] {
    X(q[2]);
    let q1: qreg[8] = ccx(q, 1, 2, a);
    let q2: qreg[8] = ccx(q1, 3, a, a + 1);
    X(q2[2]);
    let q3: qreg[8] = ccx(q2, 0, 1, a + 2);
    X(q3[a + 1]);
    X(q3[a + 2]);
    let q4: qreg[8] = ccx(q3, a + 1, a + 2, 4);
    X(q4[4]);
    // Undo the scratch qubits
    X(q4[a + 1]);
    X(q4[a + 2]);
    let q5: qreg[8] = ccx(q4, 0, 1, a + 2);
    X(q5[2]);
    let q6: qreg[8] = ccx(q5, 3, a, a + 1);
    let q7: qreg[8] = ccx(q6, 1, 2, a);
    X(q7[2]);
    return q7;
}

fn diffuser(q: qreg[8], a: int) -> qreg[8] {
    for i in range(0, 4) {
        H(q[i]);
        X(q[i]);
    }
    let q1: qreg[8] = ccx(q, 0, 1, a);
    let q2: qreg[8] = ccx(q1, 2, a, a + 1);
    let q3: qreg[8] = ccx(q2, 3, a + 1, 4);
    let q4: qreg[8] = ccx(q3, 2, a, a + 1);
    let q5: qreg[8] = ccx(q4, 0, 1, a);
    for i in range(0, 4) {
        X(q5[i]);
        H(q5[i]);
    }
    X(q5[4]);
    return q5;
}

fn search() -> (cbit, cbit, cbit, cbit)
    // test:begin
    expect 0000: 8.81%, 0001: 8.81%, 0010: 8.81%, 0011: 8.81%, 0100: 8.81%, 0101: 0.61%,
        0110: 8.81%, 0111: 8.81%, 1000: 8.81%, 1001: 8.81%, 1010: 8.81%, 1011: 8.81%, 1100: 0.61%,
        1101: 0.61%, 1110: 0.61%, 1111: 0.61%
    // test:end
{
    qreg q[8] = |00000000>;
    X(q[4]);
    for i in range(0, 4) {
        H(q[i]);
    }
    H(q[4]);
    let q1: qreg[8] = oracle(q, 5);
    let q2: qreg[8] = diffuser(q1, 5);
    let q3: qreg[8] = oracle(q2, 5);
    let q4: qreg[8] = diffuser(q3, 5);
    return (measure(q4[0]), measure(q4[1]), measure(q4[2]), measure(q4[3]));
}

fn main() -> int {
    let c: (cbit, cbit, cbit, cbit) = search();
    return 0;
}
