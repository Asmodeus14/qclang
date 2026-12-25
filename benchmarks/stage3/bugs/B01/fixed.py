# B01. A qubit in superposition is thrown away (fixed)

from guppylang import guppy
from guppylang.std.quantum import h, measure, qubit


@guppy
def apply_hadamard() -> None:
    q = qubit()
    h(q)
    measure(q)


@guppy
def main() -> None:
    apply_hadamard()
