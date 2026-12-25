// B10. The start state is prepared on the wrong qubit (buggy)

fn make_bell(a: qubit, b: qubit) -> (qubit, qubit)
    // test:begin
    given 00 expect |01> + |10>
    // test:end
{
    X(a);   // bug: should be b
    H(a);
    CNOT(a, b);
    return (a, b);
}

fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    let pair: (qubit, qubit) = make_bell(a, b);
    let c0: cbit = measure(pair.0);
    let c1: cbit = measure(pair.1);
    return 0;
}
