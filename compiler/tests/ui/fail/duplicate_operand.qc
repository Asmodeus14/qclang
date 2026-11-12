// expect-error: passed more than once
fn main() -> int {
    qreg q[2] = |00>;
    CNOT(q[1], q[1]);
    return 0;
}
