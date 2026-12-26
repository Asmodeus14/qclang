fn one(q: qubit) -> qubit
    given 0 expect |1>
{
    // Add a gate here.
    return q;
}

fn plus(q: qubit) -> qubit
    given 0 expect |0> + |1>
{
    // Add a gate here.
    return q;
}

fn minus(q: qubit) -> qubit
    given 0 expect 0: 50%, 1: 50%
    given 0 expect |0> - |1>
{
    H(q);
    // The percentages are right already. What is missing?
    return q;
}

fn main() -> int {
    qubit q = |0>;
    let result: qubit = minus(q);
    return 0;
}
