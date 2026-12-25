// expect-error: condition must be bool
fn main() -> int {
    let n: int = 1;
    if (n) { return 1; }
    return 0;
}
