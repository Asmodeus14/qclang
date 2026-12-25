// B02. The same qubits are passed twice to one operation (buggy)

// a = a xor b, if c is 1
fn subtract(a: qreg[2], b: qreg[2], c: qubit) -> qreg[2] {
    for i in range(0, 2) {
        // Toffoli with controls c and b[i], target a[i]
        H(a[i]);
        CNOT(b[i], a[i]);
        RZ(-0.7853981633974483, a[i]);
        CNOT(c, a[i]);
        RZ(0.7853981633974483, a[i]);
        CNOT(b[i], a[i]);
        RZ(-0.7853981633974483, a[i]);
        CNOT(c, a[i]);
        RZ(0.7853981633974483, a[i]);
        H(a[i]);
        RZ(0.7853981633974483, b[i]);
        CNOT(c, b[i]);
        RZ(0.7853981633974483, c);
        RZ(-0.7853981633974483, b[i]);
        CNOT(c, b[i]);
    }
    return a;
}

fn main() -> int {
    qreg remainder[2] = |10>;
    qreg divisor[2] = |11>;
    qubit control = |1>;
    let left: qreg[2] = subtract(remainder, remainder, control);   // bug: same register twice
    let c0: cbit = measure(left[0]);
    let c1: cbit = measure(left[1]);
    return 0;
}
