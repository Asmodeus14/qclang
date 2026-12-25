// B12. `RX(pi/2)` used as the square root of `X` in a Toffoli (fixed)

// The inverse of T
fn tdg(q: qreg[3], i: int) -> qreg[3] {
    Z(q[i]);
    S(q[i]);
    T(q[i]);
    return q;
}

// Controlled square root of X
fn csx(q: qreg[3], c: int, t: int) -> qreg[3] {
    H(q[t]);
    T(q[c]);
    T(q[t]);
    CNOT(q[c], q[t]);
    let q1: qreg[3] = tdg(q, t);
    CNOT(q1[c], q1[t]);
    H(q1[t]);
    return q1;
}

// The inverse of csx
fn csxdg(q: qreg[3], c: int, t: int) -> qreg[3] {
    H(q[t]);
    let q1: qreg[3] = tdg(q, c);
    let q2: qreg[3] = tdg(q1, t);
    CNOT(q2[c], q2[t]);
    T(q2[t]);
    CNOT(q2[c], q2[t]);
    H(q2[t]);
    return q2;
}

// Flips q[0] if q[1] and q[2] are 1
fn my_toffoli(q: qreg[3]) -> qreg[3]
    // test:begin
    given 000 expect exactly |000>
    given 001 expect exactly |001>
    given 010 expect exactly |010>
    given 011 expect exactly |111>
    given 100 expect exactly |100>
    given 101 expect exactly |101>
    given 110 expect exactly |110>
    given 111 expect exactly |011>
    // test:end
{
    let q1: qreg[3] = csx(q, 1, 0);
    CNOT(q1[2], q1[1]);
    let q2: qreg[3] = csxdg(q1, 1, 0);
    CNOT(q2[2], q2[1]);
    let q3: qreg[3] = csx(q2, 2, 0);
    return q3;
}

fn main() -> int {
    qreg q[3] = |001>;
    H(q[0]);
    H(q[1]);
    let r: qreg[3] = my_toffoli(q);
    H(r[0]);
    H(r[1]);
    mut cbit c[3];
    for i in range(0, 3) {
        c[i] = measure(r[i]);
    }
    return 0;
}
