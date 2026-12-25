// B10. The start state is prepared on the wrong qubit (buggy)

operation MakeBell(qs : Qubit[]) : Unit {
    X(qs[0]);   // bug: should be qs[1]
    H(qs[0]);
    CNOT(qs[0], qs[1]);
}

operation Main() : Result[] {
    use qs = Qubit[2];
    MakeBell(qs);
    MResetEachZ(qs)
}

// test:begin
import Std.Diagnostics.*, Std.StatePreparation.*;

@Test()
operation MakesTheBellState() : Unit {
    use qs = Qubit[2];
    MakeBell(qs);
    Adjoint PreparePureStateD([0.0, 1.0, 1.0, 0.0], qs);
    Fact(CheckAllZero(qs), "not |01> + |10>");
}
// test:end
