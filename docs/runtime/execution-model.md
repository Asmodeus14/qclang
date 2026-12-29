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

## Registers

Every variable that creates qubits or classical bits becomes a register with its name:

| Program | Output |
|---|---|
| `qreg data[3] = \|000>;` | `qubit[3] data;` |
| `qubit anc = \|0>;` | `qubit[1] anc;` |
| `mut cbit out[3];` | `bit[3] out;` |
| `cbit r = measure(anc);` | `bit[1] r;` |
| `cbit m = measure(q[i]);` in a loop with three rounds | `bit[1] m; bit[1] m_2; bit[1] m_3;` |
| `return (measure(a), measure(b));` | `bit[2] c;` |

* All registers for qubits come first, then those for classical bits, each in the order in which the program creates them.
* A parameter, or `let b: qubit = a;`, creates nothing. The qubit keeps its first name.
* If a function returns `measure(q)`, the bit gets the name of the variable that takes the result.
* **A name that is used again** gets a number: `m`, `m_2`, `m_3`. This happens in loops, in functions that are called several times, and in inner blocks. Numbers that the program uses itself are skipped.
* **Without a variable**, neighbouring bits share a register `c`, and neighbouring qubits share a register `q`. If the program has a variable with that name, it keeps the name, and the others get `c_2` or `q_2`.
* **Reserved names** get a number at once, so `qubit x` becomes `qubit[1] x_2;`. These are the words of OpenQASM, its gates, and `pi`, `tau` and `euler`. For bits, also `items`, `keys`, `ndim`, `self`, `shape`, `size` and `values`, which Qiskit's samplers refuse.
* The names are the same with and without `-O`.

Before version 0.4.0, there was a single register `q` for all qubits and a single `c` for all bits. The numbers of the qubits and bits, and therefore the counts, are the same in both forms.

## Bit order

Counts and promises write the same result in opposite directions:

* **Counts**, from every provider of `qclang run` and from Qiskit, start with the last classical bit. The first one that the program creates is the **rightmost** digit. That is usually the first measurement, but a `mut cbit out[3];` creates its bits where it stands.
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
print(result[0].join_data().get_counts())      # e.g. {'00': 503, '11': 497}
```

`join_data()` puts the bits of all registers together, in the order of `qclang run`. `result[0].data.ra` holds the bits of one register. **Do not read `result[0].data.c`** for the complete result, as older examples do: without a register `c` it is an error, and next to other registers it silently holds only a part.

[QCLang for Qiskit users](qiskit.md) goes through this step by step.
