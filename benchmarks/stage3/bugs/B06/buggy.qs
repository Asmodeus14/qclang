// B06. A second `H` where an `X` belongs in a Bell pair (buggy)

operation MakePair(qs : Qubit[]) : Unit {
    H(qs[0]);
    H(qs[1]);   // bug: should be X
    CNOT(qs[0], qs[1]);
}

operation Main() : Result[] {
    use qs = Qubit[2];
    MakePair(qs);
    MResetEachZ(qs)
}

// test:begin
import Std.Diagnostics.*, Std.StatePreparation.*;

@Test()
operation BitsAlwaysDiffer() : Unit {
    use qs = Qubit[2];
    MakePair(qs);
    Adjoint PreparePureStateD([0.0, 1.0, 1.0, 0.0], qs);
    Fact(CheckAllZero(qs), "not |01> + |10>");
}
// test:end
