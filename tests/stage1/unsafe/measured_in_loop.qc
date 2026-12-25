// expect-error: after it was measured
// A loop measures some register slots; one of them is used afterwards.
fn main() -> int {
    qreg q[3] = |000>;
    for i in range(0, 2) {
        let r: cbit = measure(q[i]);
    }
    let k: int = 1;
    H(q[2]);
    H(q[k]);  // error-line
    return 0;
}
