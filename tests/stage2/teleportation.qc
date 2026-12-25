// tests/stage2/teleportation.qc
// Teleportation: moves the state of a qubit to another one with an entangled
// pair and two classical bits.

// `given any` covers every state of `msg`, including superpositions. Trying only
// 0 and 1 would not notice a missing Z.
fn teleport(msg: qubit) -> qubit
    given any expect same as input
{
    // 1. Alice and Bob share a Bell pair
    qubit alice = |0>;
    qubit bob = |0>;
    H(alice);
    CNOT(alice, bob);

    // 2. Alice measures the message together with her half
    CNOT(msg, alice);
    H(msg);
    let m1: cbit = measure(msg);
    let m2: cbit = measure(alice);

    // 3. Bob corrects his half with her two results
    if (m2 == 1) {
        X(bob);
    }
    if (m1 == 1) {
        Z(bob);
    }
    return bob;
}

fn main() -> int {
    qubit msg = |1>;
    let received: qubit = teleport(msg);
    let result: cbit = measure(received);   // always 1
    return 0;
}
