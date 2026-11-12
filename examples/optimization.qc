// examples/optimization.qc
// Compile with `qclang compile examples/optimization.qc -O` to see:
//  * H X X H on `a` cancel completely (adjacent inverse pairs);
//  * gates on `scratch` are removed, because it never influences a measurement.

fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    qubit scratch = |0>;

    H(a);
    X(a);
    X(a);
    H(a);

    H(b);
    X(scratch);

    let ra: cbit = measure(a);
    let rb: cbit = measure(b);
    return 0;
}
