// B01. A qubit in superposition is thrown away (buggy)

operation ApplyHadamard() : Unit {
    use q = Qubit();
    H(q);
    // bug: q is still in superposition here
}

operation Main() : Unit {
    ApplyHadamard();
}
