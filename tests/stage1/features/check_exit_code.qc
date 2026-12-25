// expect-error: out of bounds
// `check` must fail on every program that `compile` rejects. This mistake is
// only visible once the loop is evaluated.
fn main() -> int {
    qreg q[3] = |000>;
    for i in range(0, 4) {
        X(q[i]);  // error-line
    }
    return 0;
}
