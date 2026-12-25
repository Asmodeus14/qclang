// B01. A qubit in superposition is thrown away (buggy)

fn apply_hadamard() {
    qubit q = |0>;
    H(q);
    // bug: q is still in superposition here
}

fn main() -> int {
    apply_hadamard();
    return 0;
}
