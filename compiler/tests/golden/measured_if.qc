// An `if` on a measurement result, with `else`, a test for 0, one inside
// another, a measurement in a branch, and a function that returns early.
fn flip_if(q: qubit, m: cbit) -> qubit {
    if (m == 1) {
        X(q);
        return q;
    }
    return q;
}

fn main() -> int {
    qreg q[4] = |0000>;
    mut cbit c[3];
    H(q[0]);
    H(q[1]);
    c[0] = measure(q[0]);
    c[1] = measure(q[1]);
    if (c[0] == 1) {
        X(q[2]);
        if (c[1] == 0) {
            RY(0.5, q[3]);
        }
    } else {
        H(q[2]);
        c[2] = measure(q[2]);
    }
    let last: qubit = flip_if(q[3], c[2]);
    Z(last);
    return 0;
}
