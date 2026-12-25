// B17. A classical `if` on a qubit instead of a control (fixed)

// Adds 1 to the number q0 q1 if both coins are 1
operation Step(q0 : Qubit, q1 : Qubit, s : Qubit[]) : Unit {
    Controlled X([q1] + s, q0);
    Controlled X(s, q1);
}

operation Main() : Result[] {
    use (q0, q1, s) = (Qubit(), Qubit(), Qubit[2]);
    X(q1);
    ApplyToEach(X, s);
    Step(q0, q1, s);
    MResetEachZ([q0, q1] + s)
}
