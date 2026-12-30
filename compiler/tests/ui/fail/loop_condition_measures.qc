// expect-error: in the condition of a loop that a measurement controls
// How often the loop measures depends on what it measures.
fn main() -> int {
    qreg q[3] = |110>;
    let mut ones: int = 0;
    while (measure(q[ones]) == 1) { ones += 1; }
    return ones;
}
