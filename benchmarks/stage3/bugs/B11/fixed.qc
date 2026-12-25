// B11. Scratch qubits are undone in the wrong order (fixed)

// Flips q[t] if q[a] and q[b] are 1
fn ccx(q: qreg[13], a: int, b: int, t: int) -> qreg[13] {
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

// Step A: adds q0 + q1 into q4, q5 and q2 + q3 into q6, q7
fn add_pairs(q: qreg[13]) -> qreg[13] {
    let q1: qreg[13] = ccx(q, 0, 1, 5);
    let q2: qreg[13] = ccx(q1, 2, 3, 7);
    CNOT(q2[1], q2[4]);
    CNOT(q2[3], q2[6]);
    CNOT(q2[0], q2[4]);
    CNOT(q2[2], q2[6]);
    return q2;
}

// Step B: adds both sums into q8, q9, q10
fn add_sums(q: qreg[13]) -> qreg[13] {
    let q1: qreg[13] = ccx(q, 5, 7, 10);
    let q2: qreg[13] = ccx(q1, 4, 6, 9);
    CNOT(q2[6], q2[8]);
    CNOT(q2[7], q2[9]);
    CNOT(q2[4], q2[8]);
    CNOT(q2[5], q2[9]);
    return q2;
}

fn undo_add_sums(q: qreg[13]) -> qreg[13] {
    CNOT(q[5], q[9]);
    CNOT(q[4], q[8]);
    CNOT(q[7], q[9]);
    CNOT(q[6], q[8]);
    let q1: qreg[13] = ccx(q, 4, 6, 9);
    let q2: qreg[13] = ccx(q1, 5, 7, 10);
    return q2;
}

fn undo_add_pairs(q: qreg[13]) -> qreg[13] {
    CNOT(q[2], q[6]);
    CNOT(q[0], q[4]);
    CNOT(q[3], q[6]);
    CNOT(q[1], q[4]);
    let q1: qreg[13] = ccx(q, 2, 3, 7);
    let q2: qreg[13] = ccx(q1, 0, 1, 5);
    return q2;
}

// Flips the phase if exactly one search qubit is 1. q11 is a helper, q12 the phase qubit
fn oracle(q: qreg[13]) -> qreg[13] {
    let q1: qreg[13] = add_pairs(q);
    let q2: qreg[13] = add_sums(q1);
    X(q2[9]);
    X(q2[10]);
    let q3: qreg[13] = ccx(q2, 8, 9, 11);
    let q4: qreg[13] = ccx(q3, 10, 11, 12);
    let q5: qreg[13] = ccx(q4, 8, 9, 11);
    X(q5[9]);
    X(q5[10]);
    let q6: qreg[13] = undo_add_sums(q5);
    let q7: qreg[13] = undo_add_pairs(q6);
    return q7;
}

fn diffuser(q: qreg[13]) -> qreg[13] {
    for i in range(0, 4) {
        H(q[i]);
        X(q[i]);
    }
    H(q[3]);
    let q1: qreg[13] = ccx(q, 0, 1, 11);
    let q2: qreg[13] = ccx(q1, 2, 11, 3);
    let q3: qreg[13] = ccx(q2, 0, 1, 11);
    H(q3[3]);
    for i in range(0, 4) {
        X(q3[i]);
        H(q3[i]);
    }
    return q3;
}

fn search() -> (cbit, cbit, cbit, cbit)
    // test:begin
    expect 1000: 25%, 0100: 25%, 0010: 25%, 0001: 25%
    // test:end
{
    qreg q[13] = |0000000000001>;
    H(q[12]);
    for i in range(0, 4) {
        H(q[i]);
    }
    let q1: qreg[13] = oracle(q);
    let q2: qreg[13] = diffuser(q1);
    return (measure(q2[0]), measure(q2[1]), measure(q2[2]), measure(q2[3]));
}

fn main() -> int {
    let c: (cbit, cbit, cbit, cbit) = search();
    return 0;
}
