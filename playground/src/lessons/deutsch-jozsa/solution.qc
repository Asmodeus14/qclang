// 00 means that f is constant, anything else that it is balanced.
fn deutsch_jozsa(f: int) -> (cbit, cbit)
    given f = 0 expect 00: 100%
    given f = 1 expect 00: 100%
    given f = 2 expect 10: 100%
    given f = 3 expect 11: 100%
{
    qubit x = |0>;
    qubit y = |0>;
    qubit out = |1>;

    // 1. Prepare all four inputs at once, and out.
    H(x);
    H(y);
    H(out);

    // 2. Ask f, only once.
    let asked: (qubit, qubit, qubit) = ask(f, x, y, out);

    // 3. Turn the signs into a result.
    H(asked.0);
    H(asked.1);
    return (measure(asked.0), measure(asked.1));
}

// Flips out if f(x, y) = 1.
// 0: always 0    1: always 1    2: x    3: x xor y
fn ask(f: int, x: qubit, y: qubit, out: qubit) -> (qubit, qubit, qubit) {
    if (f == 1) {
        X(out);
    }
    if (f == 2) {
        CNOT(x, out);
    }
    if (f == 3) {
        CNOT(x, out);
        CNOT(y, out);
    }
    return (x, y, out);
}

fn main() -> int {
    let answer: (cbit, cbit) = deutsch_jozsa(3);
    return 0;
}
