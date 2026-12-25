# B12. `RX(pi/2)` used as the square root of `X` in a Toffoli (buggy)

from guppylang import guppy
from guppylang.std.angles import angle, pi
from guppylang.std.builtins import array, output
from guppylang.std.quantum import collect_measurements, crz, cx, h, measure_array, qubit, x


@guppy
def crx(control: qubit, target: qubit, theta: angle) -> None:
    h(target)
    crz(control, target, theta)
    h(target)


@guppy
def my_toffoli(t: qubit, a: qubit, b: qubit) -> None:
    # Flips t if a and b are 1
    crx(a, t, pi / 2)  # bug: rx(pi / 2) is not
    cx(b, a)
    crx(a, t, -pi / 2)  # the square root of x
    cx(b, a)
    crx(b, t, pi / 2)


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
