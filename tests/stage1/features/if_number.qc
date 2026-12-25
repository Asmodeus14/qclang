// Only the branch that is taken appears in the circuit.
fn main() -> int {
    qreg q[4] = |0000>;
    let n: int = 7;
    if (n == 7) {
        RY(0.4, q[0]);
    } else {
        X(q[0]);
    }
    if (n < 3) {
        X(q[1]);
    } else if (n < 10) {
        RX(1.1, q[1]);
    } else {
        H(q[1]);
    }
    for i in range(0, 4) {
        if ((i == 1) | (i == 3)) {
            H(q[i]);
        }
    }
    if (n != 7) {
        X(q[3]);
    }
    return 0;
}
