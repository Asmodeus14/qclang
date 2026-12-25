// expect-error: measure() takes a single qubit
fn main() -> int {
    qreg q[2] = |00>;
    let r: cbit = measure(q);
    return 0;
}
