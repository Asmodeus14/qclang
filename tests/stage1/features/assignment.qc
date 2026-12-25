// A changed variable has its new value from then on, in every kind of update.
fn main() -> int {
    qreg q[4] = |0000>;
    let mut n: int = 0;
    n = 2;
    X(q[n]);
    n += 1;
    H(q[n]);
    n -= 2;
    RY(0.4, q[n]);
    let mut t: float = 0.5;
    t *= 3.0;
    RX(t, q[0]);
    let mut on: bool = false;
    on = !on;
    if (on) {
        n = n - 1;
    }
    Z(q[n]);
    return 0;
}
