# B20. Phase estimation with a wrong inverse QFT (fixed)

from guppylang import guppy
from guppylang.std.angles import angle, pi
from guppylang.std.builtins import array, output
from guppylang.std.quantum import (
    collect_measurements,
    crz,
    cx,
    discard,
    h,
    measure_array,
    qubit,
    rz,
    x,
)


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
    for i in range(2, -1, -1):
        h(q[i])
        for m in range(i - 1, -1, -1):
            cp(q[i], q[m], -2 * pi / 2 ** (i - m + 1))


@guppy
def main() -> None:
    q = array(qubit() for _ in range(3))
    target = qubit()
    x(target)
    for i in range(3):
        h(q[i])
        cp(q[i], target, 2 * pi * 0.75 * 2 ** (2 - i))
    inverse_qft(q)
    output("c", collect_measurements(measure_array(q)))
    discard(target)


# test:begin
def test_finds_three_quarters() -> None:
    assert main.emulator(4).with_shots(100).run().register_counts()["c"] == {"110": 100}
# test:end
