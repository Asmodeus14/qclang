# B19. W state built with equal splits (fixed)

import math

from guppylang import guppy
from guppylang.std.angles import angle
from guppylang.std.builtins import array, comptime, output
from guppylang.std.quantum import collect_measurements, cx, discard_array, measure_array, qubit, ry, toffoli, x


# Rotation angle that splits off 1/n of what is left
SHARE = {n: 2 * math.asin(math.sqrt(1 / n)) / math.pi for n in (2, 3, 4)}


@guppy
def cry(control: qubit, target: qubit, theta: angle) -> None:
    ry(target, theta / 2)
    cx(control, target)
    ry(target, -theta / 2)
    cx(control, target)


@guppy
def make_w(q: array[qubit, 4]) -> None:
    # helper: "q0, q1 are 0" and "q0, q1, q2 are 0"
    helper = array(qubit() for _ in range(2))
    ry(q[0], angle(comptime(SHARE[4])))
    x(q[0])
    cry(q[0], q[1], angle(comptime(SHARE[3])))
    x(q[1])
    toffoli(q[0], q[1], helper[0])
    cry(helper[0], q[2], angle(comptime(SHARE[2])))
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
