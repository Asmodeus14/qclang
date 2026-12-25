// B08. Rotation about the wrong axis (buggy)

fn turn(q: qubit) -> qubit
    // test:begin
    given 0 expect 1: 100%
    // test:end
{
    H(q);
    RZ(-1.5707963267948966, q);   // bug: wrong axis
    return q;
}

fn main() -> int {
    qubit q = |0>;
    let turned: qubit = turn(q);
    let result: cbit = measure(turned);
    return 0;
}
