// expect-error: expects qubit operands
// examples/invalid/type_error.qc
// Rejected by the type checker.

fn main() -> int {
    qubit q = |0>;
    let n: int = 3;
    H(n);                  // error: Gate H expects qubit operands
    let flag: bool = 1;    // error: Type mismatch
    return 0;
}
