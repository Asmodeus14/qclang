// Functions of the library, also under another name.
import std::states;
import std::gates as more;

fn main() -> int {
    qreg q[3] = |000>;
    states::ghz3(q);
    more::ccz(q[0], q[1], q[2]);
    cbit c = measure(q[2]);
    return 0;
}
