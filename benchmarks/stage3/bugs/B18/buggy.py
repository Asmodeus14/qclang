# B18. The Grover oracle marks two answers instead of one (buggy)

from guppylang import guppy
from guppylang.std.builtins import array, output
from guppylang.std.quantum import collect_measurements, cz, h, measure_array, qubit, toffoli, x


@guppy
def ccz(q: array[qubit, 3]) -> None:
    h(q[2])
    toffoli(q[0], q[1], q[2])
    h(q[2])


@guppy
def oracle(q: array[qubit, 3]) -> None:
    # Flips the phase of 101
    cz(q[0], q[2])  # bug: also flips 111


@guppy
def diffuser(q: array[qubit, 3]) -> None:
    for i in range(3):
        h(q[i])
        x(q[i])
    ccz(q)
    for i in range(3):
        x(q[i])
        h(q[i])


@guppy
def main() -> None:
    q = array(qubit() for _ in range(3))
    for i in range(3):
        h(q[i])
    for _ in range(2):
        oracle(q)
        diffuser(q)
    output("c", collect_measurements(measure_array(q)))


# test:begin
def test_finds_101() -> None:
    assert abs(main.emulator(3).with_shots(1000).run().register_counts()["c"]["101"] - 945) < 50
# test:end
