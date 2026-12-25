// B16. The state is measured before it is used (buggy)

operation MakeGhz(qs : Qubit[]) : Unit {
    H(qs[0]);
    for i in 0..3 {
        CNOT(qs[i], qs[i + 1]);
    }
    let c = MeasureEachZ(qs);   // bug: this collapses the state
}

operation Main() : Result[] {
    use qs = Qubit[5];
    MakeGhz(qs);
    // Back to 00000 if the state is right
    for i in 3..-1..0 {
        CNOT(qs[i], qs[i + 1]);
    }
    H(qs[0]);
    MResetEachZ(qs)
}

// test:begin
import Std.Diagnostics.*, Std.StatePreparation.*;

@Test()
operation DeliversTheGhzState() : Unit {
    use qs = Qubit[5];
    MakeGhz(qs);
    Adjoint PreparePureStateD([1.0] + [0.0, size = 30] + [1.0], qs);
    Fact(CheckAllZero(qs), "not a GHZ state");
}
// test:end
