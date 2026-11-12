// expect-error: measured more than once
fn main() -> int {
    qreg q[2] = |00>;
    for i in range(0, 2) { let a: cbit = measure(q[i]); }
    let r: cbit = measure(q[1 - 0]);
    return 0;
}
