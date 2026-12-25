// expect-error: used after measurement
// A mistake inside a function other than `main`.
fn read(q: qubit) -> cbit {
    let r: cbit = measure(q);
    H(q);  // error-line
    return r;
}

fn main() -> int {
    qubit a = |0>;
    let r: cbit = read(a);
    return 0;
}
