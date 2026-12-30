// Gates that OpenQASM's `stdgates.inc` does not have.

// CZ with two controls: |111> changes its sign, everything else stays. The order of the three
// qubits does not matter.
pub fn ccz(inout a: qubit, inout b: qubit, inout c: qubit)
    given 110 expect exactly |110>
    given 111 expect exactly -|111>
    given any expect exactly same as _ccz_by_phases
{
    H(c);
    CCX(a, b, c);
    H(c);
}

// Without `CCX`: quarter turns that only add up to a sign if all three qubits are 1.
fn _ccz_by_phases(inout a: qubit, inout b: qubit, inout c: qubit) {
    CP(1.5707963267948966, b, c);
    CNOT(a, b);
    CP(-1.5707963267948966, b, c);
    CNOT(a, b);
    CP(1.5707963267948966, a, c);
}
