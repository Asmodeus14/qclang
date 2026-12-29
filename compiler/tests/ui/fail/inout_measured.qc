// expect-error: `inout` qubit 'q' is measured on one path, so the caller cannot get it back
fn read(inout q: qubit, now: bool) {
    H(q);
    if (now) {
        cbit r = measure(q);
    }
}

fn main() -> int {
    qubit q = |0>;
    read(q, false);
    return 0;
}
