# B14. The two angles of an inverse QFT are swapped (buggy)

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
def main() -> None:
    q = array(qubit() for _ in range(3))
    target = qubit()
    x(target)
    for i in range(3):
        h(q[i])
        for _ in range(2**i):
            cp(q[i], target, pi / 4)  # controlled t
    # Inverse QFT
    swap(q[0], q[2])
    h(q[0])
    cp(q[0], q[1], -pi / 4)  # bug: the two angles are swapped
    h(q[1])
    cp(q[0], q[2], -pi / 2)
    cp(q[1], q[2], -pi / 4)
    h(q[2])
    output("c", collect_measurements(measure_array(q)))
    discard(target)


# test:begin
def test_finds_one_eighth() -> None:
    assert main.emulator(4).with_shots(100).run().register_counts()["c"] == {"100": 100}
# test:end
