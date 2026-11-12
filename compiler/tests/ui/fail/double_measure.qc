// expect-error: measured twice
fn main() -> int {
    qubit q = |0>;
    let r: cbit = measure(q);
    let s: cbit = measure(q);
    return 0;
}
