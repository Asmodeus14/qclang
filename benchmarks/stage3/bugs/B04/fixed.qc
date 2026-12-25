// B04. The message qubit is measured before it is teleported (fixed)

fn teleport(msg: qubit) -> qubit
{
    qubit alice = |0>;
    qubit bob = |0>;
    H(alice);
    CNOT(alice, bob);
    CNOT(msg, alice);
    H(msg);
    let m1: cbit = measure(msg);
    let m2: cbit = measure(alice);
    if (m2 == 1) {
        X(bob);
    }
    if (m1 == 1) {
        Z(bob);
    }
    return bob;
}

fn main() -> int {
    qubit msg = |0>;
    H(msg);
    let received: qubit = teleport(msg);
    H(received);   // back to 0 if the message arrived
    let result: cbit = measure(received);
    return 0;
}
