"""Exact results of a Qiskit circuit, including measurements and `if`.

`results(circuit)` follows every measurement outcome and returns, for each
combination of classical bits that can occur, the quantum state left behind,
weighted by its probability. Nothing is sampled. Anything this file does not
understand raises an error.
"""
import numpy as np
from qiskit.circuit import Clbit
from qiskit.quantum_info import Operator, Statevector


def results(circuit):
    """Map each possible tuple of bits (c[0], c[1], ...) to a density matrix."""
    start = np.zeros(2**circuit.num_qubits, dtype=complex)
    start[0] = 1
    branches = [((0,) * circuit.num_clbits, start)]
    branches = _run(circuit, _indices(circuit.qubits), _indices(circuit.clbits), branches)
    out = {}
    for bits, state in branches:
        # The outer product drops the global phase, which has no physical meaning.
        out[bits] = out.get(bits, 0) + np.outer(state, state.conj())
    return out


def probabilities(result):
    return {bits: float(np.trace(rho).real) for bits, rho in sorted(result.items())}


def same(a, b):
    zero = np.zeros_like(next(iter(a.values())))
    return all(np.allclose(a.get(k, zero), b.get(k, zero), atol=1e-9) for k in a.keys() | b.keys())


def _indices(bits):
    return {bit: i for i, bit in enumerate(bits)}


def _run(circuit, qubits, clbits, branches):
    for inst in circuit.data:
        op = inst.operation
        qs = [qubits[q] for q in inst.qubits]
        cs = [clbits[c] for c in inst.clbits]
        if op.name == "measure":
            branches = [b for branch in branches for b in _measure(branch, qs[0], cs[0])]
        elif op.name == "if_else":
            after = []
            for branch in branches:
                block = op.blocks[0] if _condition(op.condition, clbits, branch[0]) else None
                if block is None and len(op.blocks) > 1:
                    block = op.blocks[1]
                if block is None:
                    after.append(branch)
                else:
                    after += _run(block, dict(zip(block.qubits, qs)), dict(zip(block.clbits, cs)), [branch])
            branches = after
        elif op.name == "barrier":
            continue
        else:
            gate = Operator(op)  # raises for anything that is not a gate
            branches = [(bits, Statevector(state).evolve(gate, qs).data) for bits, state in branches]
    return branches


def _measure(branch, qubit, clbit):
    bits, state = branch
    is_one = (np.arange(len(state)) >> qubit & 1).astype(bool)
    for value, keep in ((0, ~is_one), (1, is_one)):
        kept = np.where(keep, state, 0)
        if np.linalg.norm(kept) > 1e-12:
            yield bits[:clbit] + (value,) + bits[clbit + 1 :], kept


def _condition(condition, clbits, bits):
    # qiskit-qasm3-import only accepts `bit == bool` and `register == int`.
    if not isinstance(condition, tuple):
        raise NotImplementedError(f"condition {condition!r}")
    target, value = condition
    if isinstance(target, Clbit):
        return bits[clbits[target]] == int(value)
    return sum(bits[clbits[bit]] << i for i, bit in enumerate(target)) == int(value)
