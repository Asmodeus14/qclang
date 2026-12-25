// B20. Phase estimation with a wrong inverse QFT (buggy)

import Std.Math.*, Std.Convert.*;

operation InverseQft(q : Qubit[]) : Unit {
    let n = Length(q);
    // bug: no swap, and each H comes after its phases
    for i in n - 1..-1..0 {
        for m in n - i..-1..2 {
            Controlled R1([q[i + m - 1]], (-2.0 * PI() / IntAsDouble(2^m), q[i]));
        }
        H(q[i]);
    }
}

operation Main() : Result[] {
    use (q, target) = (Qubit[3], Qubit());
    X(target);
    ApplyToEach(H, q);
    for i in 0..2 {
        Controlled R1([q[i]], (2.0 * PI() * 0.75 * IntAsDouble(2^(2 - i)), target));
    }
    InverseQft(q);
    Reset(target);
    MResetEachZ(q)
}

// test:begin
import Std.Diagnostics.*;

@Test()
operation FindsThreeQuarters() : Unit {
    for _ in 1..20 {
        Fact(Main() == [One, One, Zero], "wrong phase");
    }
}
// test:end
