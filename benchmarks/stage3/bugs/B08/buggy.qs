// B08. Rotation about the wrong axis (buggy)

import Std.Math.*;

operation Turn(q : Qubit) : Unit {
    H(q);
    Rz(-PI() / 2.0, q);   // bug: wrong axis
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
