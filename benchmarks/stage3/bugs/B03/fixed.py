# B03. Scratch qubits are reset while still entangled (fixed)

from guppylang import guppy
from guppylang.std.builtins import array, output
from guppylang.std.quantum import (
    collect_measurements,
    discard,
    discard_array,
    h,
    measure_array,
    qubit,
    toffoli,
    x,
)


@guppy
def compute(s: array[qubit, 4], a: array[qubit, 3]) -> None:
    # a[1] = s1 and not s2 and s3, a[2] = s0 and s1, both inverted
    x(s[2])
    toffoli(s[1], s[2], a[0])
    toffoli(s[3], a[0], a[1])
    x(s[2])
    toffoli(s[0], s[1], a[2])
    x(a[1])
    x(a[2])


@guppy
def uncompute(s: array[qubit, 4], a: array[qubit, 3]) -> None:
    x(a[2])
    x(a[1])
    toffoli(s[0], s[1], a[2])
    x(s[2])
    toffoli(s[3], a[0], a[1])
    toffoli(s[1], s[2], a[0])
    x(s[2])


@guppy
def oracle(s: array[qubit, 4], m: qubit, a: array[qubit, 3]) -> None:
    # Flips the phase of the solutions: (s0 and s1) or (s1 and not s2 and s3)
    compute(s, a)
    toffoli(a[1], a[2], m)
    x(m)
    uncompute(s, a)


@guppy
def diffuser(s: array[qubit, 4], m: qubit, a: array[qubit, 3]) -> None:
    for i in range(4):
        h(s[i])
        x(s[i])
    toffoli(s[0], s[1], a[0])
    toffoli(s[2], a[0], a[1])
    toffoli(s[3], a[1], m)
    toffoli(s[2], a[0], a[1])
    toffoli(s[0], s[1], a[0])
    for i in range(4):
        x(s[i])
        h(s[i])
    x(m)


@guppy
def main() -> None:
    s = array(qubit() for _ in range(4))
    a = array(qubit() for _ in range(3))
    m = qubit()
    x(m)
    h(m)
    for i in range(4):
        h(s[i])
    for _ in range(2):
        oracle(s, m, a)
        diffuser(s, m, a)
    output("c", collect_measurements(measure_array(s)))
    discard_array(a)
    discard(m)


# test:begin
def test_solutions_become_rare() -> None:
    counts = main.emulator(8).with_shots(10000).run().register_counts()["c"]
    for i in range(16):
        expected = 61 if i in (5, 12, 13, 14, 15) else 881
        assert abs(counts[f"{i:04b}"] - expected) < 150
# test:end
