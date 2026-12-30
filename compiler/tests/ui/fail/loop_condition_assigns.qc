// expect-error: can only test one measured bit against 0 or 1
// `=` assigns, also in a condition. So `v` depends on `r`, and `X` would have to as well.
fn main() -> int {
    qubit a = |0>;
    qubit t = |0>;
    H(a);
    let r: cbit = measure(a);
    let mut v: bool = false;
    while (r == 1) { if (v = true) { } }
    if (v) { X(t); }
    return 0;
}
