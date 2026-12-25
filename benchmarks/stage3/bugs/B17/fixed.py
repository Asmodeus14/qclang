# B17. A classical `if` on a qubit instead of a control (fixed)

from guppylang import guppy
from guppylang.std.builtins import array, output
from guppylang.std.quantum import discard, measure, qubit, toffoli, x


@guppy
def step(q0: qubit, q1: qubit, s0: qubit, s1: qubit) -> None:
    # Adds 1 to the number q0 q1 if both coins are 1
    helper = qubit()
    toffoli(s0, s1, helper)
    toffoli(q1, helper, q0)
    toffoli(s0, s1, helper)
    toffoli(s0, s1, q1)
    discard(helper)


@guppy
def main() -> None:
    q0, q1, s0, s1 = qubit(), qubit(), qubit(), qubit()
    x(q1)
    x(s0)
    x(s1)
    step(q0, q1, s0, s1)
    c0, c1 = measure(q0).read(), measure(q1).read()
    c2, c3 = measure(s0).read(), measure(s1).read()
    output("c", array(c0, c1, c2, c3))
