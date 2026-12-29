// Both `main.qc` and `count.qc` import this file. It is read and checked once.

// Flips `target` if one or three of the qubits are 1.
pub fn flip_if_odd(inout q: qreg[3], inout target: qubit)
    given 0000 expect exactly |0000>
    given 0100 expect exactly |0101>
    given 0110 expect exactly |0110>
    given 1110 expect exactly |1111>
{
    CNOT(q[0], target);
    CNOT(q[1], target);
    CNOT(q[2], target);
}
