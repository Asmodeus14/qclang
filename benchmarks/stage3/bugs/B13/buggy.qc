// B13. `CRZ` used instead of `CP` in an inverse QFT (buggy)

// Controlled RZ gate
fn crz(angle: float, q: qreg[3], c: int, t: int) -> qreg[3] {
    RZ(angle / 2.0, q[t]);
    CNOT(q[c], q[t]);
    RZ(-angle / 2.0, q[t]);
    CNOT(q[c], q[t]);
    return q;
}

fn inverse_qft(q: qreg[3]) -> qreg[3] {
    SWAP(q[0], q[2]);
    H(q[0]);
    let q1: qreg[3] = crz(-1.5707963267948966, q, 1, 0);   // bug: crz is not a controlled phase
    H(q1[1]);
    let q2: qreg[3] = crz(-1.5707963267948966, q1, 2, 1);
    let q3: qreg[3] = crz(-0.7853981633974483, q2, 2, 0);
    H(q3[2]);
    return q3;
}

fn main() -> int {
    qreg q[3] = |000>;
    H(q);
    let r: qreg[3] = inverse_qft(q);
    mut cbit c[3];
    for i in range(0, 3) {
        c[i] = measure(r[i]);
    }
    return 0;
}

// test:begin
fn undo_qft_of_101() -> qreg[3]
    expect 101: 100%
{
    qreg q[3] = |000>;
    H(q);
    RZ(3.9269908169872414, q[0]);
    S(q[1]);
    Z(q[2]);
    return inverse_qft(q);
}
// test:end
