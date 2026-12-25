// B12. `RX(pi/2)` used as the square root of `X` in a Toffoli (fixed)

// Flips qs[0] if qs[1] and qs[2] are 1
operation MyToffoli(qs : Qubit[]) : Unit {
    Controlled SX([qs[1]], qs[0]);
    CNOT(qs[2], qs[1]);
    Controlled Adjoint SX([qs[1]], qs[0]);
    CNOT(qs[2], qs[1]);
    Controlled SX([qs[2]], qs[0]);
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
