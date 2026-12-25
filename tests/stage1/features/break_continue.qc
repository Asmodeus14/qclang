// `continue` skips one pass; `break` leaves only the innermost loop.
fn main() -> int {
    qreg q[5] = |00000>;
    for i in range(0, 5) {
        if (i == 1) {
            continue;
        }
        if (i == 4) {
            break;
        }
        RY(0.3, q[i]);
    }
    for i in range(0, 2) {
        let mut j: int = 0;
        while (true) {
            if (j > i) {
                break;
            }
            RX(0.2, q[4]);
            j += 1;
        }
        RZ(0.6, q[4]);
    }
    return 0;
}
