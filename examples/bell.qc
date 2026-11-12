// examples/bell.qc
// Prepare the Bell state (|00> + |11>) / sqrt(2) and measure both qubits.

fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;

    H(a);        // a -> (|0> + |1>) / sqrt(2)
    CNOT(a, b);  // entangle: (|00> + |11>) / sqrt(2)

    let ra: cbit = measure(a);   // measurement consumes `a`
    let rb: cbit = measure(b);   // ... and `b`

    return 0;
}
