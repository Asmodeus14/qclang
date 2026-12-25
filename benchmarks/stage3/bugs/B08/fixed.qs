// B08. Rotation about the wrong axis (fixed)

import Std.Math.*;

operation Turn(q : Qubit) : Unit {
    H(q);
    Ry(PI() / 2.0, q);
}

operation Main() : Result {
    use q = Qubit();
    Turn(q);
    MResetZ(q)
}

// test:begin
import Std.Diagnostics.*;

@Test()
operation AlwaysOne() : Unit {
    for _ in 1..20 {
        Fact(Main() == One, "measured Zero");
    }
}
// test:end
