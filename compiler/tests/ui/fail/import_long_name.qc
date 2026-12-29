// expect-error: `std::states::ghz3` is too long
import std::states;

fn main() -> int {
    qreg q[3] = |000>;
    std::states::ghz3(q);
    return 0;
}
