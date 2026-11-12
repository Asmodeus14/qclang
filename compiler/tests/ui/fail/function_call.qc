// expect-error: Call to user-defined function 'bell'
fn bell() -> () {
    return;
}
fn main() -> int {
    bell();
    return 0;
}
