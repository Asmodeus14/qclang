// expect-error: Module 'gates' is not imported
fn main() -> int {
    qreg q[3] = |000>;
    gates::ccz(q[0], q[1], q[2]);
    return 0;
}
