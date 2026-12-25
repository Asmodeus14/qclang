// B13. `CRZ` used instead of `CP` in an inverse QFT (buggy)

import Std.Math.*, Std.Convert.*;

operation InverseQft(qs : Qubit[]) : Unit {
    SWAP(qs[0], qs[2]);
    for i in 0..2 {
        for j in i - 1..-1..0 {
            // bug: Rz is not a phase gate once it is controlled
            Controlled Rz([qs[i]], (-PI() / IntAsDouble(2^(i - j)), qs[j]));
        }
        H(qs[i]);
    }
}

operation Main() : Result[] {
    use qs = Qubit[3];
    ApplyToEach(H, qs);
    InverseQft(qs);
    MResetEachZ(qs)
}

// test:begin
import Std.Canon.*, Std.Diagnostics.*;

operation RoundTrip(qs : Qubit[]) : Unit {
    ApplyQFT(qs);
    SwapReverseRegister(qs);
    InverseQft(qs);
}

@Test()
operation UndoesTheQft() : Unit {
    Fact(CheckOperationsAreEqual(3, RoundTrip, qs => ()), "does not undo the QFT");
}
// test:end
