// expect-error: Promise error at line 3:5: 'bell' does not do what it promises
fn bell(a: qubit, b: qubit) -> (qubit, qubit)
    given 00 expect 00: 50%, 11: 50%
{
    H(a);
    CNOT(b, a);
    return (a, b);
}
fn main() -> int {
    return 0;
}
