// Entangled states of a few qubits.

// The GHZ state: all three qubits are 0, or all of them are 1. Start with |000>. It is the only
// input with a meaning, so nothing is promised for others.
pub fn ghz3(inout q: qreg[3])
    given 000 expect exactly |000> + |111>
{
    H(q[0]);
    CNOT(q[0], q[1]);
    CNOT(q[1], q[2]);
}
