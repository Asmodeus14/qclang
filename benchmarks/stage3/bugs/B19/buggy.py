# B19. W state built with equal splits (buggy)

from guppylang import guppy
from guppylang.std.builtins import array, output
from guppylang.std.quantum import ch, collect_measurements, cx, discard_array, h, measure_array, qubit, toffoli, x


@guppy
def make_w(q: array[qubit, 4]) -> None:
    # helper: "q0, q1 are 0" and "q0, q1, q2 are 0"
    helper = array(qubit() for _ in range(2))
    h(q[0])  # bug: always splits off half
    x(q[0])
    ch(q[0], q[1])  # bug: the same here
    x(q[1])
    toffoli(q[0], q[1], helper[0])
    ch(helper[0], q[2])
    x(q[2])
    toffoli(helper[0], q[2], helper[1])
    cx(helper[1], q[3])
    toffoli(helper[0], q[2], helper[1])
    x(q[2])
    toffoli(q[0], q[1], helper[0])
    x(q[1])
    x(q[0])
    discard_array(helper)


@guppy
def main() -> None:
    q = array(qubit() for _ in range(4))
    make_w(q)
    output("c", collect_measurements(measure_array(q)))


# test:begin
import numpy as np
from guppylang.std.debug import state_output


@guppy
def observe() -> None:
    q = array(qubit() for _ in range(4))
    make_w(q)
    state_output("w", q)
    discard_array(q)


def test_makes_the_w_state() -> None:
    state = observe.emulator(6).run().partial_state_dicts()[0]["w"].as_single_state()
    assert np.isclose(abs(state[[1, 2, 4, 8]].sum()), 2)
# test:end
