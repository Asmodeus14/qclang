// Kets with |1> components are prepared with x gates at allocation.
fn main() -> int {
    qreg r[3] = |101>;
    qubit extra = |1>;
    let m: cbit = measure(extra);
    return 0;
}
