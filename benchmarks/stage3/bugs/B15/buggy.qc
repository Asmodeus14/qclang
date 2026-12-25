// B15. Corrections wait for a value that never comes (buggy)

fn swap_entanglement() -> (qubit, qubit)
    // test:begin
    expect |00> + |11>
    // test:end
{
    qreg q[4] = |0000>;
    mut cbit c[5];
    H(q[0]);
    H(q[2]);
    CNOT(q[0], q[1]);
    CNOT(q[2], q[3]);
    CNOT(q[1], q[2]);
    H(q[1]);
    c[2] = measure(q[2]);
    if (c[0] == 1) {   // bug: this bit is never set
        X(q[3]);
    }
    c[1] = measure(q[1]);
    if (c[0] == 1) {   // bug: the same here
        Z(q[3]);
    }
    return (q[0], q[3]);
}

fn main() -> int {
    let pair: (qubit, qubit) = swap_entanglement();
    let c0: cbit = measure(pair.0);
    let c1: cbit = measure(pair.1);
    return 0;
}
