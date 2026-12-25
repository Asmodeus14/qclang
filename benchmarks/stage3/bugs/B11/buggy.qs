// B11. Scratch qubits are undone in the wrong order (buggy)

// Step A: adds s0 + s1 into u0, u1 and s2 + s3 into u2, u3
operation AddPairs(s : Qubit[], u : Qubit[]) : Unit is Adj {
    CCNOT(s[0], s[1], u[1]);
    CCNOT(s[2], s[3], u[3]);
    CNOT(s[1], u[0]);
    CNOT(s[3], u[2]);
    CNOT(s[0], u[0]);
    CNOT(s[2], u[2]);
}

// Step B: adds both sums into t
operation AddSums(u : Qubit[], t : Qubit[]) : Unit is Adj {
    CCNOT(u[1], u[3], t[2]);
    CCNOT(u[0], u[2], t[1]);
    CNOT(u[2], t[0]);
    CNOT(u[3], t[1]);
    CNOT(u[0], t[0]);
    CNOT(u[1], t[1]);
}

// Flips the phase if exactly one search qubit is 1
operation Oracle(s : Qubit[], m : Qubit) : Unit {
    use (u, t, h) = (Qubit[4], Qubit[3], Qubit());
    AddPairs(s, u);
    AddSums(u, t);
    X(t[1]);
    X(t[2]);
    CCNOT(t[0], t[1], h);
    CCNOT(t[2], h, m);
    CCNOT(t[0], t[1], h);
    X(t[1]);
    X(t[2]);
    AddPairs(s, u);   // bug: undone in the wrong order
    AddSums(u, t);
}

operation Diffuser(s : Qubit[]) : Unit {
    ApplyToEach(H, s);
    ApplyToEach(X, s);
    Controlled Z(s[0..2], s[3]);
    ApplyToEach(X, s);
    ApplyToEach(H, s);
}

operation Main() : Result[] {
    use (s, m) = (Qubit[4], Qubit());
    X(m);
    H(m);
    ApplyToEach(H, s);
    Oracle(s, m);
    Diffuser(s);
    Reset(m);
    MResetEachZ(s)
}
