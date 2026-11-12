# Execution model

## What a compiled program means

A QCLang program denotes **one quantum circuit**: the sequence of allocations, gates and measurements that `main` performs once all classical code has been evaluated at compile time. The OpenQASM output is that circuit.

* Qubits start in |0⟩ (plus an `x` for each `|1>` initialisation).
* Gates act in program order. Instructions on disjoint qubits may be executed in parallel by a backend. `depth` reports the layered length.
* Each `measure` writes one classical bit. The program's observable output is the joint distribution of those bits.
* The value `main` returns, and any classical computation on measurement results, are **not** part of the circuit. The compiler warns when such code exists.

## Running the output

QCLang produces text. It does not contact any simulator or quantum computer. To execute a compiled program, pass the `.qasm` file to an external tool. For example, with Qiskit:

```python
from qiskit import qasm2
from qiskit.primitives import StatevectorSampler

circuit = qasm2.load("examples/bell.qasm", include_path=qasm2.LEGACY_INCLUDE_PATH)
result = StatevectorSampler().run([circuit], shots=1000).result()
print(result[0].data.c.get_counts())      # e.g. {'00': 503, '11': 497}
```

Submitting to real hardware requires a provider account and that provider's tooling (transpilation to the device's native gates and coupling map, queueing, error mitigation). This is outside QCLang's scope today.

## Local smoke testing

`qclang run file.qc --simulate` executes one shot on the built-in experimental simulator. See [Runtime architecture](runtime-architecture.md).
