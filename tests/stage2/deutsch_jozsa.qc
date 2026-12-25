// tests/stage2/deutsch_jozsa.qc
// Deutsch-Jozsa: f(x, y) is either constant or 1 for exactly half of the inputs
// (balanced). Asking once is enough to know which.

// Flips `out` if f(x, y) = 1. The number `f` chooses the function:
// 0: always 0    1: always 1    2: x    3: x xor y
// `exactly`, because phases count too when it is used on a superposition.
fn oracle(f: int, x: qubit, y: qubit, out: qubit) -> (qubit, qubit, qubit)
    given 110, f = 0 expect exactly |110>
    given 110, f = 1 expect exactly |111>
    given 110, f = 2 expect exactly |111>
    given 110, f = 3 expect exactly |110>
{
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

// Gives 00 if f is constant, and something else if it is balanced.
fn deutsch_jozsa(f: int) -> (cbit, cbit)
    given f = 0 expect 00: 100%
    given f = 1 expect 00: 100%
    given f = 2 expect 10: 100%
    given f = 3 expect 11: 100%
{
    qubit x = |0>;
    qubit y = |0>;
    qubit out = |1>;
    H(x);
    H(y);
    H(out);

    // Asks for all four inputs at once
    let asked: (qubit, qubit, qubit) = oracle(f, x, y, out);

    H(asked.0);
    H(asked.1);
    return (measure(asked.0), measure(asked.1));
}

fn main() -> int {
    let answer: (cbit, cbit) = deutsch_jozsa(3);   // 11: balanced
    return 0;
}
