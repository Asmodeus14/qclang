// B05. Teleportation without the `H` that makes the Bell pair (buggy)

fn teleport(msg: qubit) -> qubit
    // test:begin
    given any expect same as input
    // test:end
{
    qubit alice = |0>;
    qubit bob = |0>;
    // bug: H(alice) is missing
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
    RY(1.0471975511965976, msg);
    let received: qubit = teleport(msg);
    RY(-1.0471975511965976, received);   // back to 0 if the message arrived
    let result: cbit = measure(received);
    return 0;
}
