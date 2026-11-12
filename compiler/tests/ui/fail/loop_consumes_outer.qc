// expect-error: inside a loop
fn main() -> int {
    qubit q = |0>;
    for i in range(0, 3) {
        let r: cbit = measure(q);
    }
    return 0;
}
