# B12. `RX(pi/2)` used as the square root of `X` in a Toffoli (fixed)

from guppylang import guppy
from guppylang.std.angles import pi
from guppylang.std.builtins import array, output
from guppylang.std.quantum import collect_measurements, crz, cx, h, measure_array, qubit, rz, x


@guppy
def csx(control: qubit, target: qubit) -> None:
    # Controlled square root of x
    h(target)
    crz(control, target, pi / 2)
    rz(control, pi / 4)
    h(target)


@guppy
def csxdg(control: qubit, target: qubit) -> None:
    # The inverse of csx
    h(target)
    crz(control, target, -pi / 2)
    rz(control, -pi / 4)
    h(target)


@guppy
def my_toffoli(t: qubit, a: qubit, b: qubit) -> None:
    # Flips t if a and b are 1
    csx(a, t)
    cx(b, a)
    csxdg(a, t)
    cx(b, a)
    csx(b, t)


@guppy
def main() -> None:
    q = array(qubit() for _ in range(3))
    x(q[2])
    h(q[0])
    h(q[1])
    my_toffoli(q[0], q[1], q[2])
    h(q[0])
    h(q[1])
    output("c", collect_measurements(measure_array(q)))


# test:begin
from guppylang.std.quantum import toffoli


@guppy
def apply_and_undo() -> None:
    q = array(qubit() for _ in range(6))
    for i in range(3):
        h(q[i])
        cx(q[i], q[i + 3])
    my_toffoli(q[0], q[1], q[2])
    toffoli(q[1], q[2], q[0])
    for i in range(3):
        cx(q[i], q[i + 3])
        h(q[i])
    output("c", collect_measurements(measure_array(q)))


def test_is_a_toffoli() -> None:
    assert apply_and_undo.emulator(6).with_shots(1000).run().register_counts()["c"] == {"000000": 1000}
# test:end
