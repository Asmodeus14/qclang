// The step is used, forwards and backwards. The CNOT chain only reaches q[0]
// if the second loop really counts down.
fn main() -> int {
    qreg q[5] = |00000>;
    for i in range(0, 5, 2) {
        RY(0.9, q[i]);
    }
    for i in range(4, 0, -1) {
        CNOT(q[i], q[i - 1]);
    }
    return 0;
}
