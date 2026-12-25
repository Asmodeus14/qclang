# B06. A second `H` where an `X` belongs in a Bell pair (buggy)

from guppylang import guppy
from guppylang.std.builtins import array, output
from guppylang.std.quantum import cx, h, measure, qubit


@guppy
def make_pair(a: qubit, b: qubit) -> None:
    h(a)
    h(b)  # bug: should be x
    cx(a, b)


@guppy
def main() -> None:
    a, b = qubit(), qubit()
    make_pair(a, b)
    output("c", array(measure(a).read(), measure(b).read()))


# test:begin
def test_bits_always_differ() -> None:
    counts = main.emulator(2).with_shots(1000).run().register_counts()["c"]
    assert set(counts) == {"01", "10"}
    assert abs(counts["01"] - 500) < 100
# test:end
