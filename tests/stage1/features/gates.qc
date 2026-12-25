// Every gate without an angle, arranged so that phase mistakes show up.
fn main() -> int {
    qreg q[3] = |000>;
    H(q[0]);
    T(q[0]);
    H(q[0]);
    S(q[0]);
    CNOT(q[0], q[1]);
    Y(q[1]);
    H(q[1]);
    Z(q[1]);
    SWAP(q[1], q[2]);
    X(q[1]);
    H(q[2]);
    return 0;
}
