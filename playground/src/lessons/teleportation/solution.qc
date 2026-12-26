fn teleport(msg: qubit) -> qubit
    given 0 expect |0>
    given 1 expect |1>
    given any expect same as input
{
    // 1. Alice and Bob share a Bell pair.
    qubit alice = |0>;
    qubit bob = |0>;
    H(alice);
    CNOT(alice, bob);

    // 2. Alice measures msg together with her half.
    CNOT(msg, alice);
    H(msg);
    let m1: cbit = measure(msg);
    let m2: cbit = measure(alice);

    // 3. Bob corrects his half with her two results.
    if (m2 == 1) {
        X(bob);
    }
    if (m1 == 1) {
        Z(bob);
    }
    return bob;
}

fn main() -> int {
    // The message is |0> - |1>.
    qubit msg = |0>;
    H(msg);
    Z(msg);
    let received: qubit = teleport(msg);
    return 0;
}
