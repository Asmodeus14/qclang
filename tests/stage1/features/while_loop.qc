// `while` runs until its condition is false, and not at all if it starts false.
fn main() -> int {
    qreg q[4] = |0000>;
    let mut i: int = 0;
    while (i < 3) {
        RY(0.5, q[i]);
        CNOT(q[i], q[i + 1]);
        i += 1;
    }
    while (i < 3) {
        X(q[0]);
    }
    return 0;
}
