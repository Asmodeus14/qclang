# B10. The start state is prepared on the wrong qubit (buggy)

from guppylang import guppy
from guppylang.std.builtins import array, output
from guppylang.std.quantum import cx, h, measure, qubit, x


@guppy
def make_bell(a: qubit, b: qubit) -> None:
    x(a)  # bug: should be b
    h(a)
    cx(a, b)


@guppy
def main() -> None:
    a, b = qubit(), qubit()
    make_bell(a, b)
    output("c", array(measure(a).read(), measure(b).read()))


# test:begin
@guppy
def make_and_undo() -> None:
    a, b = qubit(), qubit()
    make_bell(a, b)
    cx(a, b)
    h(a)
    output("c", array(measure(a).read(), measure(b).read()))


def test_makes_the_bell_state() -> None:
    assert make_and_undo.emulator(2).with_shots(100).run().register_counts()["c"] == {"01": 100}
# test:end
