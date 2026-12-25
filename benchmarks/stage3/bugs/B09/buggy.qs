// B09. Control and target swapped in two controlled rotations (buggy)

import Std.Math.*;

operation Rotate(qs : Qubit[]) : Unit {
    Controlled Rz([qs[2]], (PI() / 2.0, qs[0]));   // bug: control and target swapped
    Controlled Rz([qs[2]], (PI() / 4.0, qs[1]));   // bug: the same here
}

operation Main() : Result[] {
    use qs = Qubit[3];
    H(qs[0]);
    Rotate(qs);
    H(qs[0]);
    MResetEachZ(qs)
}

// test:begin
import Std.Diagnostics.*;

operation Wanted(qs : Qubit[]) : Unit is Adj {
    Controlled Rz([qs[0]], (PI() / 2.0, qs[1]));
    Controlled Rz([qs[0]], (PI() / 4.0, qs[2]));
}

@Test()
operation RotatesAsWanted() : Unit {
    Fact(CheckOperationsAreEqual(3, Rotate, Wanted), "wrong rotations");
}
// test:end
