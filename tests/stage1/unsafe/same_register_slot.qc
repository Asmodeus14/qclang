// expect-error: same qubit
// Two different index expressions that name the same register slot.
fn main() -> int {
    qreg q[3] = |000>;
    let i: int = 1;
    let j: int = 3 - 2;
    CNOT(q[i], q[j]);  // error-line
    return 0;
}
