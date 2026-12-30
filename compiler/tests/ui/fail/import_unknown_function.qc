// expect-error: Module 'states' has no function 'ghz'
import std::states;

fn main() -> int {
    qreg q[3] = |000>;
    states::ghz(q);
    return 0;
}
