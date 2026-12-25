// expect-error: unexpected character '#'
fn main() -> int {
    qubit q = |0>;
    H(q) # comment-like junk
    return 0;
}
