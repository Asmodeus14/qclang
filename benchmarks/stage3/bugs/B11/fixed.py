# B11. Scratch qubits are undone in the wrong order (fixed)

from guppylang import guppy
from guppylang.std.builtins import array, output
from guppylang.std.quantum import (
    collect_measurements,
    cx,
    discard,
    discard_array,
    h,
    measure_array,
    qubit,
    toffoli,
    x,
)


@guppy
def add_pairs(s: array[qubit, 4], u: array[qubit, 4]) -> None:
    # Step A: adds s0 + s1 into u0, u1 and s2 + s3 into u2, u3
    toffoli(s[0], s[1], u[1])
    toffoli(s[2], s[3], u[3])
    cx(s[1], u[0])
    cx(s[3], u[2])
    cx(s[0], u[0])
    cx(s[2], u[2])


@guppy
def add_sums(u: array[qubit, 4], t: array[qubit, 3]) -> None:
    # Step B: adds both sums into t
    toffoli(u[1], u[3], t[2])
    toffoli(u[0], u[2], t[1])
    cx(u[2], t[0])
    cx(u[3], t[1])
    cx(u[0], t[0])
    cx(u[1], t[1])


@guppy
def undo_add_sums(u: array[qubit, 4], t: array[qubit, 3]) -> None:
    cx(u[1], t[1])
    cx(u[0], t[0])
    cx(u[3], t[1])
    cx(u[2], t[0])
    toffoli(u[0], u[2], t[1])
    toffoli(u[1], u[3], t[2])


@guppy
def undo_add_pairs(s: array[qubit, 4], u: array[qubit, 4]) -> None:
    cx(s[2], u[2])
    cx(s[0], u[0])
    cx(s[3], u[2])
    cx(s[1], u[0])
    toffoli(s[2], s[3], u[3])
    toffoli(s[0], s[1], u[1])


@guppy
def oracle(s: array[qubit, 4], m: qubit) -> None:
    # Flips the phase if exactly one search qubit is 1
    u = array(qubit() for _ in range(4))
    t = array(qubit() for _ in range(3))
    helper = qubit()
    add_pairs(s, u)
    add_sums(u, t)
    x(t[1])
    x(t[2])
    toffoli(t[0], t[1], helper)
    toffoli(t[2], helper, m)
    toffoli(t[0], t[1], helper)
    x(t[1])
    x(t[2])
    undo_add_sums(u, t)
    undo_add_pairs(s, u)
    discard_array(u)
    discard_array(t)
    discard(helper)


@guppy
def diffuser(s: array[qubit, 4]) -> None:
    helper = qubit()
    for i in range(4):
        h(s[i])
        x(s[i])
    h(s[3])
    toffoli(s[0], s[1], helper)
    toffoli(s[2], helper, s[3])
    toffoli(s[0], s[1], helper)
    h(s[3])
    for i in range(4):
        x(s[i])
        h(s[i])
    discard(helper)


@guppy
def main() -> None:
    s = array(qubit() for _ in range(4))
    m = qubit()
    x(m)
    h(m)
    for i in range(4):
        h(s[i])
    oracle(s, m)
    diffuser(s)
    output("c", collect_measurements(measure_array(s)))
    discard(m)


# test:begin
def test_finds_the_four_answers() -> None:
    counts = main.emulator(13).with_shots(1000).run().register_counts()["c"]
    assert set(counts) == {"1000", "0100", "0010", "0001"}
    assert all(abs(n - 250) < 100 for n in counts.values())
# test:end
