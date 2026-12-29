// expect-error: is passed more than once to function 'link'
fn link(inout a: qubit, inout b: qubit) {
    CNOT(a, b);
}

fn main() -> int {
    qreg q[3] = |000>;
    for i in range(0, 3) {
        link(q[i], q[2 - i]);
    }
    return 0;
}
