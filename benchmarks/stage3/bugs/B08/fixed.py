# B08. Rotation about the wrong axis (fixed)

from guppylang import guppy
from guppylang.std.angles import pi
from guppylang.std.builtins import output
from guppylang.std.quantum import h, measure, qubit, ry


@guppy
def turn(q: qubit) -> None:
    h(q)
    ry(q, pi / 2)


@guppy
def main() -> None:
    q = qubit()
    turn(q)
    output("c", measure(q).read())


# test:begin
def test_always_one() -> None:
    assert main.emulator(1).with_shots(100).run().register_counts()["c"] == {"1": 100}
# test:end
