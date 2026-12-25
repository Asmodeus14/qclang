"""The right answer for each feature test, written by hand as a Qiskit circuit.

These are worked out from what the QCLang program says, never copied from
compiler output. Qubits and bits are numbered in the order the program creates
them.
"""
from math import pi

from qiskit import QuantumCircuit


def gates():
    qc = QuantumCircuit(3)
    qc.h(0)
    qc.t(0)
    qc.h(0)
    qc.s(0)
    qc.cx(0, 1)
    qc.y(1)
    qc.h(1)
    qc.z(1)
    qc.swap(1, 2)
    qc.x(1)
    qc.h(2)
    return qc


def registers():
    qc = QuantumCircuit(4, 4)
    qc.x([1, 2, 3])  # |011> sets r[1] and r[2]; `extra` is qubit 3
    qc.h([0, 1, 2])
    qc.rz(0.8, 2)
    qc.h([0, 1, 2])
    qc.cx(3, 0)
    qc.measure([0, 1, 2, 3], [3, 2, 1, 0])
    return qc


def rotations():
    qc = QuantumCircuit(3)
    qc.rx(0.7, 0)
    qc.ry(-1.3, 1)
    qc.h(2)
    qc.rz(2.1, 2)
    qc.h(2)
    return qc


def computed_angles():
    qc = QuantumCircuit(3)
    qc.ry(0.25, 0)
    qc.ry(0.5, 1)
    qc.ry(1.0, 2)
    qc.rx(pi / 3, 0)
    qc.rz(0.1 - pi / 4, 1)
    return qc


def assignment():
    qc = QuantumCircuit(4)
    qc.x(2)
    qc.h(3)
    qc.ry(0.4, 1)
    qc.rx(1.5, 0)
    qc.z(0)
    return qc


def while_loop():
    qc = QuantumCircuit(4)
    for i in range(3):
        qc.ry(0.5, i)
        qc.cx(i, i + 1)
    return qc


def break_continue():
    qc = QuantumCircuit(5)
    for i in (0, 2, 3):
        qc.ry(0.3, i)
    # The inner loop runs once for i = 0 and twice for i = 1.
    qc.rx(0.2, 4)
    qc.rz(0.6, 4)
    qc.rx(0.4, 4)
    qc.rz(0.6, 4)
    return qc


def loop_step():
    qc = QuantumCircuit(5)
    qc.ry(0.9, [0, 2, 4])
    qc.cx(4, 3)
    qc.cx(3, 2)
    qc.cx(2, 1)
    qc.cx(1, 0)
    return qc


def function_call():
    qc = QuantumCircuit(2, 2)
    qc.x(1)
    qc.ry(0.6, 0)
    qc.ry(0.5, 0)
    qc.ry(0.9, 1)
    qc.cx(0, 1)
    qc.measure([0, 1], [0, 1])
    return qc


def function_values():
    qc = QuantumCircuit(4)
    qc.x(2)  # pick(5) + pick(1) = 2 + 0
    qc.h(1)
    qc.rx(0.7, 3)  # the qubit made by fresh()
    qc.x(3)  # only the second maybe_flip() flips
    qc.cx(3, 0)
    return qc


def if_number():
    qc = QuantumCircuit(4)
    qc.ry(0.4, 0)
    qc.rx(1.1, 1)
    qc.h(1)
    qc.h(3)
    return qc


def if_measured():
    qc = QuantumCircuit(2, 2)
    qc.ry(1.1, 0)
    qc.measure(0, 0)
    with qc.if_test((qc.clbits[0], 1)):
        qc.x(1)
        qc.rx(0.3, 1)
    qc.measure(1, 1)
    return qc


def if_measured_else():
    qc = QuantumCircuit(4, 2)
    qc.ry(0.8, 0)
    qc.ry(1.9, 1)
    qc.measure([0, 1], [0, 1])
    r, s = qc.clbits
    with qc.if_test((r, 1)) as otherwise:
        qc.x(2)
        with qc.if_test((s, 0)):
            qc.ry(0.7, 3)
    with otherwise:
        qc.h(2)
        qc.cx(2, 3)
    with qc.if_test((s, 0)):
        qc.z(2)
    return qc


CIRCUITS = {
    f.__name__: f
    for f in (
        gates,
        registers,
        rotations,
        computed_angles,
        assignment,
        while_loop,
        break_continue,
        loop_step,
        function_call,
        function_values,
        if_number,
        if_measured,
        if_measured_else,
    )
}
