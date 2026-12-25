# B07. One `CNOT` too many in a three-qubit GHZ state (buggy)

from guppylang import guppy
from guppylang.std.builtins import array, output
from guppylang.std.quantum import cx, h, measure, qubit


@guppy
def make_ghz(a: qubit, b: qubit, c: qubit) -> None:
    h(a)
    cx(a, b)
    cx(a, c)
    cx(b, c)  # bug: one too many


@guppy
def main() -> None:
    a, b, c = qubit(), qubit(), qubit()
    make_ghz(a, b, c)
    output("c", array(measure(a).read(), measure(b).read(), measure(c).read()))


# test:begin
def test_all_bits_agree() -> None:
    counts = main.emulator(3).with_shots(1000).run().register_counts()["c"]
    assert set(counts) == {"000", "111"}
    assert abs(counts["000"] - 500) < 100
# test:end
