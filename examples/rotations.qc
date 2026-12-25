// examples/rotations.qc
// Parametric rotations. Angles are evaluated at compile time.

fn main() -> int {
    let theta: float = 3.141592653589793 / 4.0;
    qubit q = |0>;

    RY(2.0 * theta, q);   // ry(pi/2)
    RZ(theta, q);         // rz(pi/4)
    RX(-theta, q);        // rx(-pi/4)

    let r: cbit = measure(q);
    return 0;
}
