# B02. The same qubits are passed twice to one operation (buggy)

from guppylang import guppy
from guppylang.std.builtins import array, output
from guppylang.std.quantum import collect_measurements, discard, discard_array, measure_array, qubit, toffoli, x


@guppy
def subtract(a: array[qubit, 2], b: array[qubit, 2], c: qubit) -> None:
    # a = a xor b, if c is 1
    for i in range(2):
        toffoli(c, b[i], a[i])


@guppy
def main() -> None:
    remainder = array(qubit() for _ in range(2))
    divisor = array(qubit() for _ in range(2))
    control = qubit()
    x(remainder[0])
    x(divisor[0])
    x(divisor[1])
    x(control)
    subtract(remainder, remainder, control)  # bug: same register twice
    output("c", collect_measurements(measure_array(remainder)))
    discard_array(divisor)
    discard(control)
