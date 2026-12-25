// expect-error: may have been measured
// Measured on only one side of an `if`, then used after it.
fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    H(a);
    let r: cbit = measure(a);
    if (r == 1) {
        let s: cbit = measure(b);
    }
    H(b);  // error-line
    return 0;
}
