// expect-error: Use of moved quantum value
fn main() -> int {
    qubit a = |0>;
    let b: qubit = a;
    CNOT(a, b);
    return 0;
}
