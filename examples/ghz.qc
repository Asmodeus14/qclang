// examples/ghz.qc
// Three-qubit GHZ state (|000> + |111>) / sqrt(2) using a register and loops.

fn main() -> int {
    qreg q[3] = |000>;

    H(q[0]);
    for i in range(0, 2) {
        CNOT(q[i], q[i + 1]);
    }

    mut cbit c[3];   // mutable classical register receiving the results
    for i in range(0, 3) {
        c[i] = measure(q[i]);
    }

    return 0;
}
