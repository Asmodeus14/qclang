// expect-error: can only test one measured bit against 0 or 1
fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    qubit target = |0>;
    H(a);
    H(b);
    let r: cbit = measure(a);
    let s: cbit = measure(b);
    if (r == 1 & s == 1) {
        X(target);
    }
    return 0;
}
