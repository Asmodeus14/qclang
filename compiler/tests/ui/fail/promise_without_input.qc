// expect-error: The promise does not say which input it is about
fn flip(q: qubit) -> qubit
    expect |1>
{
    X(q);
    return q;
}
fn main() -> int {
    return 0;
}
