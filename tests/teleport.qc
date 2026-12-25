// tests/teleport.qc
// Quantum teleportation: moves the state of `msg` to `bob` with an entangled
// pair and two classical bits.

// Takes all three qubits. `msg` and `alice` are measured, so only `bob`, which
// now holds the message, is given back.
fn teleport(msg: qubit, alice: qubit, bob: qubit) -> qubit {
    // 1. Bell measurement
    CNOT(msg, alice);
    H(msg);
    let m1: cbit = measure(msg);
    let m2: cbit = measure(alice);

    // 2. Classical feed-forward: correct `bob` with the two results
    if (m2 == 1) {
        X(bob);
    }
    if (m1 == 1) {
        Z(bob);
    }
    return bob;
}

fn main() -> int {
    qubit msg = |1>;   // The state to teleport
    qubit alice = |0>; // Alice's half of the pair
    qubit bob = |0>;   // Bob's half of the pair

    // Entangle Alice and Bob
    H(alice);
    CNOT(alice, bob);

    let received: qubit = teleport(msg, alice, bob);

    // Bob's qubit is now |1>, whatever Alice measured
    let result: cbit = measure(received);
    if (result == 1) {
        return 1; // Success
    }
    return 0; // Failure
}
