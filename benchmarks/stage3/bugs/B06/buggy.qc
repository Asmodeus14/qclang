// B06. A second `H` where an `X` belongs in a Bell pair (buggy)

fn make_pair(a: qubit, b: qubit) -> (qubit, qubit)
    // test:begin
    given 00 expect 01: 50%, 10: 50%
    // test:end
{
    H(a);
    H(b);   // bug: should be X
    CNOT(a, b);
    return (a, b);
}

fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    let pair: (qubit, qubit) = make_pair(a, b);
    let c0: cbit = measure(pair.0);
    let c1: cbit = measure(pair.1);
    return 0;
}
