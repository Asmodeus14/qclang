// expect-error: used after measurement
// examples/invalid/use_after_measure.qc
// Rejected: a measured qubit is consumed and cannot be used again.

fn main() -> int {
    qubit q = |0>;
    H(q);
    let r: cbit = measure(q);
    X(q);   // error: Qubit 'q' used after measurement
    return 0;
}
