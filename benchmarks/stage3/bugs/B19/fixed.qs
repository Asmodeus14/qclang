// B19. W state built with equal splits (fixed)

import Std.Math.*, Std.Convert.*;

operation MakeW(qs : Qubit[]) : Unit {
    let last = Length(qs) - 1;
    for i in 0..last {
        ApplyToEach(X, qs[0..i - 1]);
        if i < last {
            // Splits off an equal share of what is left
            let angle = 2.0 * ArcSin(Sqrt(1.0 / IntAsDouble(last + 1 - i)));
            Controlled Ry(qs[0..i - 1], (angle, qs[i]));
        } else {
            Controlled X(qs[0..i - 1], qs[i]);
        }
        ApplyToEach(X, qs[0..i - 1]);
    }
}

operation Main() : Result[] {
    use qs = Qubit[4];
    MakeW(qs);
    MResetEachZ(qs)
}

// test:begin
import Std.Diagnostics.*, Std.StatePreparation.*;

@Test()
operation MakesTheWState() : Unit {
    use qs = Qubit[4];
    MakeW(qs);
    Adjoint PreparePureStateD([0.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0] + [0.0, size = 7], qs);
    Fact(CheckAllZero(qs), "not a W state");
}
// test:end
