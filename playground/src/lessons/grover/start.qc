// Finds 11 among 00, 01, 10 and 11 with one question.
fn search() -> (cbit, cbit)
    expect 11: 100%
{
    qubit a = |0>;
    qubit b = |0>;
    H(a);
    H(b);
    let marked: (qubit, qubit) = mark(a, b);
    let found: (qubit, qubit) = mirror(marked.0, marked.1);
    return (measure(found.0), measure(found.1));
}

// Changes the sign of |11> and nothing else.
fn mark(a: qubit, b: qubit) -> (qubit, qubit)
    given 01 expect exactly |01>
    given 10 expect exactly |10>
    given 11 expect exactly -|11>
{
    // This flips b. It should change the sign instead.
    CNOT(a, b);
    return (a, b);
}

// Mirrors all amplitudes at their average.
fn mirror(a: qubit, b: qubit) -> (qubit, qubit)
    given 00 expect |00> - |01> - |10> - |11>
{
    H(a);
    H(b);
    // Something is missing here ...
    let m: (qubit, qubit) = mark(a, b);
    // ... and here.
    H(m.0);
    H(m.1);
    return m;
}

fn main() -> int {
    let result: (cbit, cbit) = search();
    return 0;
}
