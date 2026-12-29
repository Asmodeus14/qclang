// Counting qubits that are 1. The path of an import starts at the file that it stands in.
import "parity.qc";

// Writes the number of ones into `n`, which starts as |00>.
pub fn ones(inout q: qreg[3], inout n: qreg[2])
    given 00000 expect exactly |00000>
    given 10000 expect exactly |10001>
    given 01100 expect exactly |01110>
    given 11100 expect exactly |11111>
{
    _flip_if_two(q, n[0]);
    parity::flip_if_odd(q, n[1]);
}

// Only for this file: without `pub`, other files cannot call it.
fn _flip_if_two(inout q: qreg[3], inout target: qubit) {
    CCX(q[0], q[1], target);
    CCX(q[0], q[2], target);
    CCX(q[1], q[2], target);
}
