# B13. `CRZ` used instead of `CP` in an inverse QFT (fixed)

from guppylang import guppy
from guppylang.std.angles import angle, pi
from guppylang.std.builtins import array, output
from guppylang.std.quantum import collect_measurements, crz, cx, h, measure_array, qubit, rz


@guppy
def cp(control: qubit, target: qubit, theta: angle) -> None:
    crz(control, target, theta)
    rz(control, theta / 2)


@guppy
def swap(a: qubit, b: qubit) -> None:
    cx(a, b)
    cx(b, a)
    cx(a, b)


@guppy
def inverse_qft(q: array[qubit, 3]) -> None:
    swap(q[0], q[2])
    for i in range(3):
        for j in range(i - 1, -1, -1):
            cp(q[i], q[j], -pi / 2 ** (i - j))
        h(q[i])


@guppy
def main() -> None:
    q = array(qubit() for _ in range(3))
    for i in range(3):
        h(q[i])
    inverse_qft(q)
    output("c", collect_measurements(measure_array(q)))


# test:begin
@guppy
def undo_qft_of_101() -> None:
    q = array(qubit() for _ in range(3))
    for i in range(3):
        h(q[i])
        rz(q[i], pi * (5 * 2**i / 4))
    inverse_qft(q)
    output("c", collect_measurements(measure_array(q)))


def test_undoes_the_qft() -> None:
    assert undo_qft_of_101.emulator(3).with_shots(100).run().register_counts()["c"] == {"101": 100}
# test:end
