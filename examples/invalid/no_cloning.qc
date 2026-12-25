// expect-error: Use of moved quantum value 'a'
// examples/invalid/no_cloning.qc
// Rejected: binding a qubit to a new name moves it; the old name is unusable.

fn main() -> int {
    qubit a = |0>;
    let b: qubit = a;   // `a` is moved into `b`
    H(a);               // error: Use of moved quantum value 'a'
    let r: cbit = measure(b);
    return 0;
}
