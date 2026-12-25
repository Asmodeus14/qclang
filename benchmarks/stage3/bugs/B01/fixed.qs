// B01. A qubit in superposition is thrown away (fixed)

operation ApplyHadamard() : Unit {
    use q = Qubit();
    H(q);
    Reset(q);
}

operation Main() : Unit {
    ApplyHadamard();
}
