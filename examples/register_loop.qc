// examples/register_loop.qc
// Classical control flow is evaluated at compile time: only even-indexed
// qubits are flipped, so the register is prepared in |1010> (q[0] and q[2] set).

fn main() -> int {
    qreg q[4] = |0000>;

    for i in range(0, 4) {
        if (i / 2 * 2 == i) {
            X(q[i]);
        }
    }

    for i in range(0, 4, 2) {   // step 2: i = 0, 2
        Z(q[i]);
    }

    H(q);   // a single-qubit gate on a whole register applies it to every qubit

    for i in range(0, 4) {
        let m: cbit = measure(q[i]);
    }
    return 0;
}
