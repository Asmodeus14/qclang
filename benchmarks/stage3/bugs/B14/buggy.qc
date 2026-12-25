// B14. The two angles of an inverse QFT are swapped (buggy)

// Controlled phase gate
fn cp(angle: float, q: qreg[4], c: int, t: int) -> qreg[4] {
    RZ(angle / 2.0, q[c]);
    RZ(angle / 2.0, q[t]);
    CNOT(q[c], q[t]);
    RZ(-angle / 2.0, q[t]);
    CNOT(q[c], q[t]);
    return q;
}

fn estimate_phase() -> (cbit, cbit, cbit)
    // test:begin
    expect 100: 100%
    // test:end
{
    qreg q[4] = |0001>;
    for i in range(0, 3) {
        H(q[i]);
    }
    // Controlled T: once, twice and four times
    let q1: qreg[4] = cp(0.7853981633974483, q, 0, 3);
    let q2: qreg[4] = cp(0.7853981633974483 * 2.0, q1, 1, 3);
    let q3: qreg[4] = cp(0.7853981633974483 * 4.0, q2, 2, 3);
    // Inverse QFT
    SWAP(q3[0], q3[2]);
    H(q3[0]);
    let q4: qreg[4] = cp(-0.7853981633974483, q3, 0, 1);   // bug: the two angles are swapped
    H(q4[1]);
    let q5: qreg[4] = cp(-1.5707963267948966, q4, 0, 2);
    let q6: qreg[4] = cp(-0.7853981633974483, q5, 1, 2);
    H(q6[2]);
    return (measure(q6[0]), measure(q6[1]), measure(q6[2]));
}

fn main() -> int {
    let c: (cbit, cbit, cbit) = estimate_phase();
    return 0;
}
