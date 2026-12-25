// expect-error: may have been measured
fn main() -> int {
    qubit q = |0>;
    let flag: bool = true;
    if (flag) {
        let r: cbit = measure(q);
    }
    X(q);
    return 0;
}
