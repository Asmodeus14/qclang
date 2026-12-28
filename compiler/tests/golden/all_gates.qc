// Every gate QCLang can emit, in order.
fn main() -> int {
    qreg q[3] = |000>;
    H(q[0]); X(q[1]); Y(q[2]); Z(q[0]); S(q[1]); T(q[2]);
    RX(0.5, q[0]); RY(-1.25, q[1]); RZ(3, q[2]);
    CNOT(q[0], q[1]);
    SWAP(q[1], q[2]);
    Sdg(q[0]); Tdg(q[1]); SX(q[2]); P(0.75, q[0]);
    CY(q[0], q[1]); CZ(q[1], q[2]); CH(q[2], q[0]);
    CP(0.5, q[0], q[2]); CRX(-0.5, q[1], q[0]); CRY(1.5, q[2], q[1]); CRZ(2, q[0], q[1]);
    CCX(q[2], q[0], q[1]);
    CSWAP(q[1], q[2], q[0]);
    return 0;
}
