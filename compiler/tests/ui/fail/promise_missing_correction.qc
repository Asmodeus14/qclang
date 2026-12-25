// expect-error: actual:   |0> + |1> (50%) or |0> - |1> (50%)
fn teleport(msg: qubit) -> qubit
    given any expect same as input
{
    qubit alice = |0>;
    qubit bob = |0>;
    H(alice);
    CNOT(alice, bob);
    CNOT(msg, alice);
    H(msg);
    cbit m1 = measure(msg);
    cbit m2 = measure(alice);
    if (m2 == 1) { X(bob); }
    // `if (m1 == 1) { Z(bob); }` is missing.
    return bob;
}
fn main() -> int {
    return 0;
}
