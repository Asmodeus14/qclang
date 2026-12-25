// expect-error: `qif`
// Something the compiler can't handle is an error with its line number.
fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    H(a);
    qif (a) {  // error-line
        X(b);
    }
    return 0;
}
