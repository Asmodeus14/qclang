// tests/stage2/bell_pair.qc
// Bell pair: entangles two qubits. The input chooses one of the four Bell states.

fn bell_pair(a: qubit, b: qubit) -> (qubit, qubit)
    given 00 expect 00: 50%, 11: 50%
    given 00 expect |00> + |11>
    given 01 expect |01> + |10>
    given 10 expect |00> - |11>
    given 11 expect |01> - |10>
{
    H(a);
    CNOT(a, b);
    return (a, b);
}

fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    let pair: (qubit, qubit) = bell_pair(a, b);

    // Both bits are 0 or both are 1
    let x: cbit = measure(pair.0);
    let y: cbit = measure(pair.1);
    return 0;
}
