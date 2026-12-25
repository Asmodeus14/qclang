// expect-error: Rotation angle must be a compile-time numeric constant
fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    let r: cbit = measure(a);
    let mut t: float = 0.0;
    if (r == 1) { t = 1.0; }
    RX(t, b);
    return 0;
}
