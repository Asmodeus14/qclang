// `&&` and `||` leave no trace in the output: what is known is decided at compile time, and a
// measured bit is tested as usual.
fn main() -> int {
    qreg q[3] = |000>;
    let n: int = 0;
    if (n != 0 && 10 / n > 1) { X(q[0]); } else { H(q[0]); }
    for i in range(0, 3) {
        if (i == 0 || i > 1 && i < 3) { Z(q[i]); }
    }
    let r: cbit = measure(q[0]);
    if (n == 0 && r == 1) { X(q[1]); }
    if (n == 1 || r == 0) { X(q[2]); } else { Y(q[2]); }
    return 0;
}
