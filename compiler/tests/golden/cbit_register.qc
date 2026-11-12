// Measurement results written into a classical register slot by slot.
fn main() -> int {
    qreg q[3] = |000>;
    mut cbit c[3];
    H(q[0]);
    CNOT(q[0], q[2]);
    for i in range(0, 3) {
        c[2 - i] = measure(q[i]);
    }
    return 0;
}
