# B01. A qubit in superposition is thrown away (buggy)

from guppylang import guppy
from guppylang.std.quantum import h, qubit


@guppy
def apply_hadamard() -> None:
    q = qubit()
    h(q)
    # bug: q is still in superposition here


@guppy
def main() -> None:
    apply_hadamard()
