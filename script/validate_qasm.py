#!/usr/bin/env python3
"""Independently validate QCLang's OpenQASM 3 output with Qiskit.

Not part of the Rust build: Qiskit is only needed for this optional check.

    python -m venv .venv && .venv/bin/pip install qiskit qiskit-qasm3-import   # or .venv\\Scripts\\pip on Windows
    .venv/bin/python script/validate_qasm.py

What it checks:
  1. Every checked-in golden/example .qasm file parses with `qiskit.qasm3.loads`
     (the `qiskit-qasm3-import` package, built on the OpenQASM 3 reference parser).
  2. For selected examples, the circuit's ideal statevector (measurements
     removed) matches the analytically expected state.
  3. The gates that `U` becomes have the same matrix as Qiskit's `UGate`, with
     the same global phase.

Exit status is non-zero if any check fails.
"""
import math
import pathlib
import sys

try:
    import numpy as np
    import qiskit_qasm3_import  # noqa: F401 - used by qiskit.qasm3.loads
    from qiskit import QuantumCircuit, qasm3
    from qiskit.quantum_info import Operator, Statevector
    import qiskit
except ImportError:  # pragma: no cover
    sys.exit("qiskit and qiskit-qasm3-import are required; see the module docstring")

ROOT = pathlib.Path(__file__).resolve().parent.parent
QASM_DIRS = [ROOT / "examples", ROOT / "examples" / "modules", ROOT / "compiler" / "tests" / "golden", ROOT / "tests", ROOT / "tests" / "stage2"]


def unitary_part(circuit):
    """Copy of `circuit` without measurements (they are all terminal here)."""
    return circuit.remove_final_measurements(inplace=False)


def expect_state(path, expected):
    circuit = qasm3.loads(path.read_text())
    state = Statevector.from_instruction(unitary_part(circuit))
    ok = state.equiv(Statevector(expected))
    print(f"  statevector {path.relative_to(ROOT)}: {'OK' if ok else 'MISMATCH'}")
    if not ok:
        print("    got", np.round(state.data, 6))
    return ok


def expect_matrix(path, expected):
    got = Operator(qasm3.loads(path.read_text())).data
    ok = np.allclose(got, Operator(expected).data, rtol=0, atol=1e-12)
    print(f"  matrix {path.relative_to(ROOT)}: {'OK' if ok else 'MISMATCH'}")
    return ok


def main():
    print(f"qiskit {qiskit.__version__}")
    failures = 0
    files = sorted(p for d in QASM_DIRS for p in d.glob("*.qasm"))
    for path in files:
        try:
            circuit = qasm3.loads(path.read_text())
            ops = dict(circuit.count_ops())
            print(f"  parse {path.relative_to(ROOT)}: OK "
                  f"(qubits={circuit.num_qubits}, clbits={circuit.num_clbits}, ops={ops})")
        except Exception as exc:  # noqa: BLE001 - report any parser error
            failures += 1
            print(f"  parse {path.relative_to(ROOT)}: FAILED: {exc}")

    s = 1 / math.sqrt(2)
    # Qiskit orders basis states little-endian (qubit 0 is the rightmost bit).
    bell = np.zeros(4, dtype=complex)
    bell[0b00] = bell[0b11] = s
    ghz = np.zeros(8, dtype=complex)
    ghz[0b000] = ghz[0b111] = s
    # register_loop.qc: |0101> (q0, q2 set) -> Z on q0,q2 -> H on all qubits.
    # H|1> = |->, H(Z|0>) = H|0> = |+>; i.e. (|-> on q0, q2) ⊗ (|+> on q1, q3)
    plus = np.array([s, s])
    minus = np.array([s, -s])
    reg = np.kron(np.kron(plus, minus), np.kron(plus, minus))  # q3 q2 q1 q0
    # std_library.qc: `ghz3`, then `ccz` changes the sign of |111>.
    library = np.zeros(8, dtype=complex)
    library[0b000], library[0b111] = s, -s
    # modules/main.qc: |000>|00>|0> and |111>|11>|1>, for q, n and odd.
    modules = np.zeros(64, dtype=complex)
    modules[0b000000] = modules[0b111111] = s
    checks = [
        (ROOT / "examples" / "bell.qasm", bell),
        (ROOT / "examples" / "ghz.qasm", ghz),
        (ROOT / "examples" / "register_loop.qasm", reg),
        (ROOT / "compiler" / "tests" / "golden" / "std_library.qasm", library),
        (ROOT / "examples" / "modules" / "main.qasm", modules),
    ]
    for path, expected in checks:
        if not expect_state(path, expected):
            failures += 1

    # u_gate.qc, with Qiskit's own gate. Its order is theta, phi, lambda too.
    u_gate = QuantumCircuit(3)
    u_gate.u(1.1, 0.4, -2.3, 0)
    u_gate.u(0.7, 1.4, 3, [1, 2])
    u_gate.cx(0, 1)
    u_gate.u(-0.7, 0, 1.25, 1)
    if not expect_matrix(ROOT / "compiler" / "tests" / "golden" / "u_gate.qasm", u_gate):
        failures += 1

    print(f"{len(files)} file(s) parsed, {len(checks)} statevector and 1 matrix check(s), {failures} failure(s)")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
