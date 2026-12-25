// Initial states, whole-register gates, and results stored in chosen bits.
fn main() -> int {
    qreg r[3] = |011>;
    qubit extra = |1>;
    mut cbit c[4];
    H(r);
    RZ(0.8, r[2]);
    H(r);
    CNOT(extra, r[0]);
    c[3] = measure(r[0]);
    c[2] = measure(r[1]);
    c[1] = measure(r[2]);
    c[0] = measure(extra);
    return 0;
}
