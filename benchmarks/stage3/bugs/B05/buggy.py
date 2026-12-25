# B05. Teleportation without the `H` that makes the Bell pair (buggy)

from guppylang import guppy
from guppylang.std.angles import pi
from guppylang.std.builtins import array, output, owned
from guppylang.std.quantum import cx, h, measure, qubit, ry, x, z


@guppy
def teleport(msg: qubit @ owned, bob: qubit) -> None:
    alice = qubit()
    # bug: h(alice) is missing
    cx(alice, bob)
    cx(msg, alice)
    h(msg)
    if measure(alice).read():
        x(bob)
    if measure(msg).read():
        z(bob)


@guppy
def main() -> None:
    msg, bob = qubit(), qubit()
    ry(msg, pi / 3)
    teleport(msg, bob)
    ry(bob, -pi / 3)  # back to 0 if the message arrived
    output("c", measure(bob).read())


# test:begin
@guppy
def send_half() -> None:
    partner, msg, bob = qubit(), qubit(), qubit()
    h(partner)
    cx(partner, msg)
    teleport(msg, bob)
    cx(partner, bob)
    h(partner)
    output("c", array(measure(partner).read(), measure(bob).read()))


def test_any_message_arrives() -> None:
    assert send_half.emulator(4).with_shots(100).run().register_counts()["c"] == {"00": 100}
# test:end
