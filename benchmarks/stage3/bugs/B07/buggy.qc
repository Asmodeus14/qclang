// B07. One `CNOT` too many in a three-qubit GHZ state (buggy)

fn make_ghz(a: qubit, b: qubit, c: qubit) -> (qubit, qubit, qubit)
    // test:begin
    given 000 expect 000: 50%, 111: 50%
    // test:end
{
    H(a);
    CNOT(a, b);
    CNOT(a, c);
    CNOT(b, c);   // bug: one too many
    return (a, b, c);
}

fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    qubit c = |0>;
    let ghz: (qubit, qubit, qubit) = make_ghz(a, b, c);
    let c0: cbit = measure(ghz.0);
    let c1: cbit = measure(ghz.1);
    let c2: cbit = measure(ghz.2);
    return 0;
}
