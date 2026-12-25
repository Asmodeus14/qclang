// expect-error: `qif` is parsed but not supported
fn main() -> int {
    qubit c = |0>;
    qubit t = |0>;
    qif (c) { X(t); }
    return 0;
}
