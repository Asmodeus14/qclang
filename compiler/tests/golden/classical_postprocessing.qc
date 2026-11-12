// Classical code that depends on measurements is accepted (with a warning)
// as long as it does not control quantum operations.
fn main() -> int {
    qreg q[2] = |00>;
    H(q[0]);
    CNOT(q[0], q[1]);
    let a: cbit = measure(q[0]);
    let b: cbit = measure(q[1]);
    if (a == b) {
        return 1;
    }
    return 0;
}
