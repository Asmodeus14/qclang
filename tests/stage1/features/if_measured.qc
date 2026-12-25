// A gate that runs only when a measured bit is 1. The two outcomes have
// different probabilities, so a swapped or missing condition shows up.
fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    RY(1.1, a);
    let r: cbit = measure(a);
    if (r == 1) {
        X(b);
        RX(0.3, b);
    }
    let s: cbit = measure(b);
    return 0;
}
