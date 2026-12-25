// expect-error: recurs
// A function that calls itself, even through another one, is an error.
fn ping(q: qubit, n: int) -> qubit {
    H(q);
    return pong(q, n - 1);
}

fn pong(q: qubit, n: int) -> qubit {
    X(q);
    return ping(q, n - 1);
}

fn main() -> int {
    qubit a = |0>;
    let b: qubit = ping(a, 3);
    return 0;
}
