# B17. A classical `if` on a qubit instead of a control (buggy)

from guppylang import guppy
from guppylang.std.builtins import array, output
from guppylang.std.quantum import measure, qubit, toffoli, x


@guppy
def step(q0: qubit, q1: qubit, s0: qubit, s1: qubit) -> None:
    # Adds 1 to the number q0 q1 if both coins are 1
    toffoli(s0, s1, q1)
    if q1 == 1:  # bug: q1 is a qubit
        x(q0)
    x(q1)
    toffoli(s0, s1, q1)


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
