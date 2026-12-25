// B18. The Grover oracle marks two answers instead of one (buggy)

// Flips the phase of 101
operation Oracle(qs : Qubit[]) : Unit {
    CZ(qs[0], qs[2]);   // bug: also flips 111
}

operation Diffuser(qs : Qubit[]) : Unit {
    ApplyToEach(H, qs);
    ApplyToEach(X, qs);
    Controlled Z(qs[0..1], qs[2]);
    ApplyToEach(X, qs);
    ApplyToEach(H, qs);
}

operation Search(qs : Qubit[]) : Unit {
    ApplyToEach(H, qs);
    for _ in 1..2 {
        Oracle(qs);
        Diffuser(qs);
    }
}

operation Main() : Result[] {
    use qs = Qubit[3];
    Search(qs);
    MResetEachZ(qs)
}

// test:begin
import Std.Diagnostics.*, Std.StatePreparation.*;

@Test()
operation Finds101() : Unit {
    use qs = Qubit[3];
    Search(qs);
    Adjoint PreparePureStateD([-1.0, size = 5] + [11.0] + [-1.0, size = 2], qs);
    Fact(CheckAllZero(qs), "101 is not at 94.5%");
}
// test:end
