// Values returned from functions, calls inside calls, separate local
// variables, a fresh qubit made by a function, and an early return.
fn pick(n: int) -> int {
    let mut k: int = 0;
    if (n > 3) {
        k = 2;
    }
    return k;
}

fn pick_twice(n: int) -> int {
    return pick(n) + pick(n - 4);
}

fn fresh(angle: float) -> qubit {
    qubit q = |0>;
    RX(angle, q);
    return q;
}

fn maybe_flip(q: qubit, flip: bool) -> qubit {
    if (!flip) {
        return q;
    }
    X(q);
    return q;
}

fn main() -> int {
    qreg q[3] = |000>;
    let k: int = 1;
    X(q[pick_twice(5)]);
    H(q[k]);
    let f: qubit = fresh(0.7);
    let g: qubit = maybe_flip(f, false);
    let h: qubit = maybe_flip(g, true);
    CNOT(h, q[0]);
    return 0;
}
