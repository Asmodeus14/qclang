// B03. Scratch qubits are reset while still entangled (buggy)

// a[1] = s1 and not s2 and s3, a[2] = s0 and s1, both inverted
operation Compute(s : Qubit[], a : Qubit[]) : Unit is Adj {
    X(s[2]);
    CCNOT(s[1], s[2], a[0]);
    CCNOT(s[3], a[0], a[1]);
    X(s[2]);
    CCNOT(s[0], s[1], a[2]);
    X(a[1]);
    X(a[2]);
}

// Flips the phase of the solutions: (s0 and s1) or (s1 and not s2 and s3)
operation Oracle(s : Qubit[], m : Qubit) : Unit {
    use a = Qubit[3];
    Compute(s, a);
    CCNOT(a[1], a[2], m);
    X(m);
    ResetAll(a);   // bug: a is still entangled with s
}

operation Diffuser(s : Qubit[], m : Qubit) : Unit {
    use a = Qubit[2];
    ApplyToEach(H, s);
    ApplyToEach(X, s);
    CCNOT(s[0], s[1], a[0]);
    CCNOT(s[2], a[0], a[1]);
    CCNOT(s[3], a[1], m);
    ApplyToEach(X, s);
    X(m);
    ApplyToEach(H, s);
    ResetAll(a);   // bug: the same here
}

operation Search(s : Qubit[]) : Unit {
    use m = Qubit();
    X(m);
    H(m);
    ApplyToEach(H, s);
    for _ in 1..2 {
        Oracle(s, m);
        Diffuser(s, m);
    }
    Reset(m);
}

operation Main() : Result[] {
    use s = Qubit[4];
    Search(s);
    MResetEachZ(s)
}

// test:begin
import Std.Diagnostics.*, Std.StatePreparation.*;

@Test()
operation SolutionsBecomeRare() : Unit {
    use qs = Qubit[4];
    Search(qs);
    Adjoint PreparePureStateD([19.0, size = 5] + [-5.0] + [19.0, size = 6] + [-5.0, size = 4], qs);
    Fact(CheckAllZero(qs), "wrong probabilities");
}
// test:end
