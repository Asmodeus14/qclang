// expect-error: Use of moved quantum value
// A qubit given to a function that keeps it, then used by the caller.
fn keep(q: qubit) -> () {
    H(q);
    return;
}

fn main() -> int {
    qubit a = |0>;
    keep(a);
    X(a);  // error-line
    return 0;
}
