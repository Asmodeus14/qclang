# B04. The message qubit is measured before it is teleported (buggy)

from guppylang import guppy
from guppylang.std.builtins import output, owned
from guppylang.std.quantum import cx, h, measure, qubit, x, z


@guppy
def teleport(msg: qubit @ owned, bob: qubit) -> None:
    sent = measure(msg)  # bug: to compare it with the result later
    alice = qubit()
    h(alice)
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
    h(msg)
    teleport(msg, bob)
    h(bob)  # back to 0 if the message arrived
    output("c", measure(bob).read())
