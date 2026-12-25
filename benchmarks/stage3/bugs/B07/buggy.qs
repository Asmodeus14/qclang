// B07. One `CNOT` too many in a three-qubit GHZ state (buggy)

operation MakeGhz(qs : Qubit[]) : Unit {
    H(qs[0]);
    CNOT(qs[0], qs[1]);
    CNOT(qs[0], qs[2]);
    CNOT(qs[1], qs[2]);   // bug: one too many
}

operation Main() : Result[] {
    use qs = Qubit[3];
    MakeGhz(qs);
    MResetEachZ(qs)
}

// test:begin
import Std.Diagnostics.*, Std.StatePreparation.*;

@Test()
operation AllBitsAgree() : Unit {
    use qs = Qubit[3];
    MakeGhz(qs);
    Adjoint PreparePureStateD([1.0] + [0.0, size = 6] + [1.0], qs);
    Fact(CheckAllZero(qs), "not a GHZ state");
}
// test:end
