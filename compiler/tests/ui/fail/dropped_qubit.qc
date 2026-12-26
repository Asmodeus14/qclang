// expect-error: is dropped, so its gates have no effect
fn apply_hadamard() {
    qubit q = |0>;
    H(q);
}

fn main() -> int {
    apply_hadamard();
    return 0;
}
