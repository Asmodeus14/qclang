// expect-error: Function 'even' is recursive: even -> odd -> even
fn even(n: int) -> bool {
    if (n == 0) {
        return true;
    }
    return odd(n - 1);
}
fn odd(n: int) -> bool {
    if (n == 0) {
        return false;
    }
    return even(n - 1);
}
fn main() -> int {
    let b: bool = even(4);
    return 0;
}
