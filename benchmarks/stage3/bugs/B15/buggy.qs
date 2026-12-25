// B15. Corrections wait for a value that never comes (buggy)

import Std.Convert.*;

operation SwapEntanglement(q0 : Qubit, q3 : Qubit) : Unit {
    use (q1, q2) = (Qubit(), Qubit());
    mutable c = [Zero, size = 5];
    H(q0);
    H(q2);
    CNOT(q0, q1);
    CNOT(q2, q3);
    CNOT(q1, q2);
    H(q1);
    set c w/= 2 <- MResetZ(q2);
    if ResultArrayAsInt(c) == 1 {   // bug: c is 0 or 4 here
        X(q3);
    }
    set c w/= 1 <- MResetZ(q1);
    if ResultArrayAsInt(c) == 1 {   // bug: c is 0, 2, 4 or 6 here
        Z(q3);
    }
}

operation Main() : Result[] {
    use (q0, q3) = (Qubit(), Qubit());
    SwapEntanglement(q0, q3);
    MResetEachZ([q0, q3])
}

// test:begin
import Std.Diagnostics.*, Std.StatePreparation.*;

@Test()
operation OuterQubitsAreEntangled() : Unit {
    for _ in 1..20 {
        use qs = Qubit[2];
        SwapEntanglement(qs[0], qs[1]);
        Adjoint PreparePureStateD([1.0, 0.0, 0.0, 1.0], qs);
        Fact(CheckAllZero(qs), "not |00> + |11>");
    }
}
// test:end
