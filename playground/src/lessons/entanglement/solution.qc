// Both qubits always give the same result.
fn equal(a: qubit, b: qubit) -> (qubit, qubit)
    given 00 expect 00: 50%, 11: 50%
    given 00 expect |00> + |11>
{
    H(a);
    CNOT(a, b);
    return (a, b);
}

// They always give different results.
fn opposite(a: qubit, b: qubit) -> (qubit, qubit)
    given 00 expect 01: 50%, 10: 50%
    given 00 expect |01> + |10>
{
    H(a);
    CNOT(a, b);
    X(b);
    return (a, b);
}

fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    let pair: (qubit, qubit) = equal(a, b);
    let x: cbit = measure(pair.0);
    let y: cbit = measure(pair.1);
    return 0;
}
