// B01. A qubit in superposition is thrown away (fixed)

fn apply_hadamard() {
    qubit q = |0>;
    H(q);
    let result: cbit = measure(q);
}

fn main() -> int {
    apply_hadamard();
    return 0;
}
