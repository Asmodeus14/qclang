// expect-error: Cannot reassign quantum value
fn main() -> int {
    qubit q = |0>;
    q = H(q);
    return 0;
}
