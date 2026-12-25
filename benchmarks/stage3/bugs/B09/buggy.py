# B09. Control and target swapped in two controlled rotations (buggy)

from guppylang import guppy
from guppylang.std.angles import pi
from guppylang.std.builtins import array, output
from guppylang.std.quantum import collect_measurements, crz, h, measure_array, qubit


@guppy
def rotate(q: array[qubit, 3]) -> None:
    crz(q[2], q[0], pi / 2)  # bug: control and target swapped
    crz(q[2], q[1], pi / 4)  # bug: the same here


@guppy
def main() -> None:
    q = array(qubit() for _ in range(3))
    h(q[0])
    rotate(q)
    h(q[0])
    output("c", collect_measurements(measure_array(q)))


# test:begin
@guppy
def rotate_back() -> None:
    q = array(qubit() for _ in range(3))
    for i in range(3):
        h(q[i])
    rotate(q)
    crz(q[0], q[1], -pi / 2)
    crz(q[0], q[2], -pi / 4)
    for i in range(3):
        h(q[i])
    output("c", collect_measurements(measure_array(q)))


def test_rotates_as_wanted() -> None:
    assert rotate_back.emulator(3).with_shots(1000).run().register_counts()["c"] == {"000": 1000}
# test:end
