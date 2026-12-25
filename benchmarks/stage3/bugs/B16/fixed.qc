// B16. The state is measured before it is used (fixed)

fn make_ghz() -> qreg[5] {
    qreg q[5] = |00000>;
    H(q[0]);
    for i in range(0, 4) {
        CNOT(q[i], q[i + 1]);
    }
    return q;
}

fn main() -> int {
    let q: qreg[5] = make_ghz();
    // Back to 00000 if the state is right
    for i in range(3, -1, -1) {
        CNOT(q[i], q[i + 1]);
    }
    H(q[0]);
    mut cbit c[5];
    for i in range(0, 5) {
        c[i] = measure(q[i]);
    }
    return 0;
}
