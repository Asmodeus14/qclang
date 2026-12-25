// expect-error: not supported by the OpenQASM 3 backend
fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    H(a);
    let r: cbit = measure(a);
    if (r == 1) {
        X(b);
    }
    return 0;
}
