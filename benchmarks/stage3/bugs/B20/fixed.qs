// B20. Phase estimation with a wrong inverse QFT (fixed)

import Std.Math.*, Std.Convert.*;

operation InverseQft(q : Qubit[]) : Unit {
    let n = Length(q);
    SwapReverseRegister(q);
    for i in n - 1..-1..0 {
        H(q[i]);
        for m in i - 1..-1..0 {
            Controlled R1([q[i]], (-2.0 * PI() / IntAsDouble(2^(i - m + 1)), q[m]));
        }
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
