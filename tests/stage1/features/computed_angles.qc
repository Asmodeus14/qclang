// Angles from arithmetic, variables and a loop.
fn main() -> int {
    qreg q[3] = |000>;
    let pi: float = 3.141592653589793;
    let mut t: float = 0.25;
    for i in range(0, 3) {
        RY(t, q[i]);
        t = t * 2.0;
    }
    RX(pi / 3.0, q[0]);
    RZ(0.1 - pi / 4.0, q[1]);
    return 0;
}
