# B08. Rotation about the wrong axis (buggy)

from guppylang import guppy
from guppylang.std.angles import pi
from guppylang.std.builtins import output
from guppylang.std.quantum import h, measure, qubit, rz


@guppy
def turn(q: qubit) -> None:
    h(q)
    rz(q, -pi / 2)  # bug: wrong axis


@guppy
def main() -> None:
    q = qubit()
    turn(q)
    output("c", measure(q).read())


# test:begin
def test_always_one() -> None:
    assert main.emulator(1).with_shots(100).run().register_counts()["c"] == {"1": 100}
# test:end
