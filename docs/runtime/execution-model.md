# Execution model

## What a compiled program means

A QCLang program denotes **one quantum circuit**: the sequence of allocations, gates and measurements that `main` performs once all classical code has been evaluated at compile time. The OpenQASM output is that circuit.

* Qubits start in |0⟩ (plus an `x` for each `|1>` initialisation).
* Gates act in program order. Instructions on disjoint qubits may be executed in parallel by a backend. `depth` reports the layered length.
* Each `measure` writes one classical bit. The program's observable output is the joint distribution of those bits, and running it N times (*shots*) estimates that distribution.
* The value `main` returns, and any classical computation on measurement results, are **not** part of the circuit. The compiler warns when such code exists.

## Running a program

```bash
qclang run prog.qc --provider local --shots 1000       # built-in simulator
qclang run prog.qc --provider qiskit-sim                # Qiskit ideal simulator
qclang run prog.qc --provider ibm-fake                  # noisy model of an IBM device
qclang run prog.qc --provider ibm                       # IBM Quantum hardware (never tried on the live service)
```

See [Runtime architecture](runtime-architecture.md) for what each provider does and [Execution on IBM Quantum](ibm-quantum.md) for setup.

## Bit order

Counts and promises write the same result in opposite directions:

* **Counts**, from every provider of `qclang run` and from Qiskit, are `c[n-1] … c[0]`. The first bit that the program measures is the **rightmost** digit.
* **[Promises](../language/promises.md)** and their error messages start with `q[0]`, the **leftmost** digit.

After `X(q[0])` on two qubits that are measured in order, a promise says `10` and the counts say `01`. Both mean that `q[0]` is 1.

## What changes on real hardware

* **Transpilation.** Before submission, the circuit is rewritten into the device's native gates and mapped onto its physical qubits. The result is the same computation, but its depth and gate counts differ from QCLang's statistics. `qclang run` prints both.
* **Noise.** Gates and measurements are imperfect, so outcomes that are impossible in theory (e.g. `01` for a Bell pair) appear with small probability. Use `ibm-fake` to preview this.
* **Queues and quotas.** Jobs are queued, and QPU time is metered by your IBM plan.

## Using the OpenQASM directly

The `.qasm` file is standard OpenQASM 3 and works with other tools. For example, with Qiskit (`pip install qiskit qiskit-qasm3-import`):

```python
from qiskit import qasm3
from qiskit.primitives import StatevectorSampler

circuit = qasm3.load("examples/bell.qasm")
result = StatevectorSampler().run([circuit], shots=1000).result()
print(result[0].data.c.get_counts())      # e.g. {'00': 503, '11': 497}
```

[QCLang for Qiskit users](qiskit.md) goes through this step by step.
