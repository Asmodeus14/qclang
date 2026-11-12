// Compiled with -O (".O.qc" suffix): cancellation + dead-qubit elimination.
fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    qubit scratch = |0>;
    H(a); X(a); X(a); H(a);
    H(b); T(b);
    CNOT(b, scratch); CNOT(b, scratch);
    X(scratch);
    let ra: cbit = measure(a);
    let rb: cbit = measure(b);
    return 0;
}
