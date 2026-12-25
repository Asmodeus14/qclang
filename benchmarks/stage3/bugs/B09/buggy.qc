// B09. Control and target swapped in two controlled rotations (buggy)

// Controlled RZ gate
fn crz(angle: float, q: qreg[3], c: int, t: int) -> qreg[3] {
    RZ(angle / 2.0, q[t]);
    CNOT(q[c], q[t]);
    RZ(-angle / 2.0, q[t]);
    CNOT(q[c], q[t]);
    return q;
}

fn rotate(q: qreg[3]) -> qreg[3]
    // test:begin
    expect same as wanted
    // test:end
{
    let q1: qreg[3] = crz(1.5707963267948966, q, 2, 0);    // bug: control and target swapped
    let q2: qreg[3] = crz(0.7853981633974483, q1, 2, 1);   // bug: the same here
    return q2;
}

fn main() -> int {
    qreg q[3] = |000>;
    H(q[0]);
    let r: qreg[3] = rotate(q);
    H(r[0]);
    mut cbit c[3];
    for i in range(0, 3) {
        c[i] = measure(r[i]);
    }
    return 0;
}

// test:begin
fn wanted(q: qreg[3]) -> qreg[3] {
    let q1: qreg[3] = crz(1.5707963267948966, q, 0, 1);
    let q2: qreg[3] = crz(0.7853981633974483, q1, 0, 2);
    return q2;
}
// test:end
