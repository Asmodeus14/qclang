# B15. Corrections wait for a value that never comes (buggy)

from guppylang import guppy
from guppylang.std.builtins import array, output
from guppylang.std.quantum import cx, h, measure, qubit, x, z


@guppy
def swap_entanglement(q0: qubit, q3: qubit) -> None:
    q1, q2 = qubit(), qubit()
    h(q0)
    h(q2)
    cx(q0, q1)
    cx(q2, q3)
    cx(q1, q2)
    h(q1)
    c = 4 * int(measure(q2).read())
    if c == 1:  # bug: c is 0 or 4 here
        x(q3)
    c += 2 * int(measure(q1).read())
    if c == 1:  # bug: c is 0, 2, 4 or 6 here
        z(q3)


@guppy
def main() -> None:
    q0, q3 = qubit(), qubit()
    swap_entanglement(q0, q3)
    output("c", array(measure(q0).read(), measure(q3).read()))


# test:begin
@guppy
def swap_and_undo() -> None:
    a, b = qubit(), qubit()
    swap_entanglement(a, b)
    cx(a, b)
    h(a)
    output("c", array(measure(a).read(), measure(b).read()))


def test_outer_qubits_are_entangled() -> None:
    assert swap_and_undo.emulator(4).with_shots(100).run().register_counts()["c"] == {"00": 100}
# test:end
