// B04. The message qubit is measured before it is teleported (buggy)

operation Teleport(msg : Qubit, bob : Qubit) : Unit {
    let sent = M(msg);   // bug: to compare it with the result later
    use alice = Qubit();
    H(alice);
    CNOT(alice, bob);
    CNOT(msg, alice);
    H(msg);
    if MResetZ(alice) == One {
        X(bob);
    }
    if MResetZ(msg) == One {
        Z(bob);
    }
}

operation Main() : Result {
    use (msg, bob) = (Qubit(), Qubit());
    H(msg);
    Teleport(msg, bob);
    H(bob);   // back to Zero if the message arrived
    MResetZ(bob)
}

// test:begin
import Std.Diagnostics.*;

operation TeleportInPlace(qs : Qubit[]) : Unit {
    use bob = Qubit();
    Teleport(qs[0], bob);
    SWAP(qs[0], bob);
}

@Test()
operation AnyMessageArrives() : Unit {
    for _ in 1..20 {
        Fact(CheckOperationsAreEqual(1, TeleportInPlace, qs => ()), "the message changed");
    }
}
// test:end
