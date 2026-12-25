// B14. The two angles of an inverse QFT are swapped (buggy)

import Std.Math.*;

operation Main() : Result[] {
    use (c, target) = (Qubit[3], Qubit());
    X(target);
    ApplyToEach(H, c);
    for i in 0..2 {
        for _ in 1..2^i {
            Controlled T([c[i]], target);
        }
    }
    // Inverse QFT
    SWAP(c[0], c[2]);
    H(c[0]);
    Controlled R1([c[0]], (-PI() / 4.0, c[1]));   // bug: the two angles are swapped
    H(c[1]);
    Controlled R1([c[0]], (-PI() / 2.0, c[2]));
    Controlled R1([c[1]], (-PI() / 4.0, c[2]));
    H(c[2]);
    Reset(target);
    MResetEachZ(c)
}

// test:begin
import Std.Diagnostics.*;

@Test()
operation FindsOneEighth() : Unit {
    for _ in 1..20 {
        Fact(Main() == [One, Zero, Zero], "wrong phase");
    }
}
// test:end
