// `U(theta, phi, lambda, q)` is written as p(lambda), ry(theta) and p(phi).
fn main() -> int {
    qubit a = |0>;
    qreg q[2] = |00>;
    let t: float = 0.7;
    U(1.1, 0.4, -2.3, a);
    U(t, 2 * t, 3, q);
    CNOT(a, q[0]);
    U(-t, 0, 1.25, q[0]);
    return 0;
}
