// A program with several files. Compile it with: qclang compile examples/modules/main.qc
import std::states;
import "lib/count.qc";
import "lib/parity.qc";

fn main() -> int {
    // All three qubits are 0, or all of them are 1.
    qreg q[3] = |000>;
    states::ghz3(q);

    // How many are 1, as a binary number: 00 or 11.
    qreg n[2] = |00>;
    count::ones(q, n);

    // The last digit once more, so both always agree.
    qubit odd = |0>;
    parity::flip_if_odd(q, odd);

    cbit two = measure(n[0]);
    cbit one = measure(n[1]);
    cbit same = measure(odd);
    return 0;
}
