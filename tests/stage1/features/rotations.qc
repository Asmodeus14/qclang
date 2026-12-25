// RX, RY and RZ use the angle they are given, including negative angles.
fn main() -> int {
    qreg q[3] = |000>;
    RX(0.7, q[0]);
    RY(-1.3, q[1]);
    H(q[2]);
    RZ(2.1, q[2]);
    H(q[2]);
    return 0;
}
