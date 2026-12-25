// B12. `RX(pi/2)` used as the square root of `X` in a Toffoli (buggy)

import Std.Math.*;

// Flips qs[0] if qs[1] and qs[2] are 1
operation MyToffoli(qs : Qubit[]) : Unit {
    Controlled Rx([qs[1]], (PI() / 2.0, qs[0]));    // bug: Rx(PI / 2) is not
    CNOT(qs[2], qs[1]);
    Controlled Rx([qs[1]], (-PI() / 2.0, qs[0]));   // the square root of X
    CNOT(qs[2], qs[1]);
    Controlled Rx([qs[2]], (PI() / 2.0, qs[0]));
}

operation Main() : Result[] {
    use qs = Qubit[3];
    X(qs[2]);
    H(qs[0]);
    H(qs[1]);
    MyToffoli(qs);
    H(qs[0]);
    H(qs[1]);
    MResetEachZ(qs)
}

// test:begin
import Std.Diagnostics.*;

@Test()
operation IsAToffoli() : Unit {
    let toffoli = qs => CCNOT(qs[1], qs[2], qs[0]);
    Fact(CheckOperationsAreEqual(3, MyToffoli, toffoli), "not a Toffoli");
}
// test:end
