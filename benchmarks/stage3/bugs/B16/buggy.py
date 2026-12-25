# B16. The state is measured before it is used (buggy)

from guppylang import guppy
from guppylang.std.builtins import array, output
from guppylang.std.quantum import collect_measurements, cx, h, measure_array, qubit


@guppy
def make_ghz() -> array[qubit, 5]:
    q = array(qubit() for _ in range(5))
    h(q[0])
    for i in range(4):
        cx(q[i], q[i + 1])
    c = measure_array(q)  # bug: this collapses the state
    return q


@guppy
def main() -> None:
    q = make_ghz()
    # Back to 00000 if the state is right
    for i in range(3, -1, -1):
        cx(q[i], q[i + 1])
    h(q[0])
    output("c", collect_measurements(measure_array(q)))
