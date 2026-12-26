// A Bell pair: two entangled qubits.
// Each promise is checked exactly when you press Run.

fn bell(a: qubit, b: qubit) -> (qubit, qubit)
    given 00 expect 00: 50%, 11: 50%
    given 00 expect |00> + |11>
    given 10 expect |00> - |11>
{
    H(a);
    CNOT(a, b);
    return (a, b);
}

fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    let pair: (qubit, qubit) = bell(a, b);

    // Remove the // below to measure the first qubit.
    // let first: cbit = measure(pair.0);
    return 0;
}
