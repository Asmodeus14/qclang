// expect-error: Use of moved quantum value
// Copying a qubit under a second name, then using both.
fn main() -> int {
    qubit a = |0>;
    H(a);
    let copy: qubit = a;
    CNOT(a, copy);  // error-line
    return 0;
}
