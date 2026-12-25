// Both branches of a measured `if`, a test for 0, and one inside another.
fn main() -> int {
    qreg q[4] = |0000>;
    RY(0.8, q[0]);
    RY(1.9, q[1]);
    let r: cbit = measure(q[0]);
    let s: cbit = measure(q[1]);
    if (r == 1) {
        X(q[2]);
        if (s == 0) {
            RY(0.7, q[3]);
        }
    } else {
        H(q[2]);
        CNOT(q[2], q[3]);
    }
    if (s == 0) {
        Z(q[2]);
    }
    return 0;
}
