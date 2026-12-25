// B02. The same qubits are passed twice to one operation (buggy)

// a = a xor b, if c is One
operation Subtract(a : Qubit[], b : Qubit[], c : Qubit) : Unit {
    for i in 0..Length(a) - 1 {
        CCNOT(c, b[i], a[i]);
    }
}

operation Main() : Result[] {
    use (remainder, divisor, control) = (Qubit[2], Qubit[2], Qubit());
    X(remainder[0]);
    X(divisor[0]);
    X(divisor[1]);
    X(control);
    Subtract(remainder, remainder, control);   // bug: same register twice
    ResetAll(divisor);
    Reset(control);
    MResetEachZ(remainder)
}
