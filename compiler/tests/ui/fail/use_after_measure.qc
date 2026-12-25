// expect-error: used after measurement
fn main() -> int {
    qubit q = |0>;
    let r: cbit = measure(q);
    H(q);
    return 0;
}
