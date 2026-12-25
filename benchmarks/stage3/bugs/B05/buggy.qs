// B05. Teleportation without the `H` that makes the Bell pair (buggy)

import Std.Math.*;

operation Teleport(msg : Qubit, bob : Qubit) : Unit {
    use alice = Qubit();
    // bug: H(alice) is missing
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
    Ry(PI() / 3.0, msg);
    Teleport(msg, bob);
    Ry(-PI() / 3.0, bob);   // back to Zero if the message arrived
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
