// expect-error: '_ccz_by_phases' is private to `std::gates`
import std::gates;

fn main() -> int {
    qreg q[3] = |000>;
    gates::_ccz_by_phases(q[0], q[1], q[2]);
    return 0;
}
