// B20. Phase estimation with a wrong inverse QFT (buggy)

// Controlled phase gate
fn cp(angle: float, q: qreg[4], c: int, t: int) -> qreg[4] {
    RZ(angle / 2.0, q[c]);
    RZ(angle / 2.0, q[t]);
    CNOT(q[c], q[t]);
    RZ(-angle / 2.0, q[t]);
    CNOT(q[c], q[t]);
    return q;
}

fn inverse_qft(q: qreg[4]) -> qreg[4] {
    // bug: no swap, and each H comes after its phases
    H(q[2]);
    let q1: qreg[4] = cp(-1.5707963267948966, q, 2, 1);
    H(q1[1]);
    let q2: qreg[4] = cp(-0.7853981633974483, q1, 2, 0);
    let q3: qreg[4] = cp(-1.5707963267948966, q2, 1, 0);
    H(q3[0]);
    return q3;
}

fn estimate_phase() -> (cbit, cbit, cbit)
    // test:begin
    expect 110: 100%
    // test:end
{
    qreg q[4] = |0001>;
    for i in range(0, 3) {
        H(q[i]);
    }
    let turn: float = 2.0 * 3.141592653589793 * 0.75;
    let q1: qreg[4] = cp(turn * 4.0, q, 0, 3);
    let q2: qreg[4] = cp(turn * 2.0, q1, 1, 3);
    let q3: qreg[4] = cp(turn, q2, 2, 3);
    let q4: qreg[4] = inverse_qft(q3);
    return (measure(q4[0]), measure(q4[1]), measure(q4[2]));
}

fn main() -> int {
    let c: (cbit, cbit, cbit) = estimate_phase();
    return 0;
}
