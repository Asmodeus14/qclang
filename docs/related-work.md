# Related work

How QCLang 0.3.0 compares with five other projects, and when one of them is the better choice. What this page says about them comes from their own documentation, read on 27 December 2026. If something is wrong or out of date, please [open an issue](https://github.com/Asmodeus14/qclang/issues).

| | Category | Type / safety model | Verification / spec checking | Output / backends | Best fit |
|---|---|---|---|---|---|
| **QCLang** `0.3.0` | Standalone language | Static and [affine](language/affine-ownership.md): a qubit cannot be copied, or used after its measurement. It may be dropped | [Promises](language/promises.md) in the source, checked by exact simulation on every build, up to 20 qubits | OpenQASM 3; built-in simulator, Qiskit simulators | Small circuits whose behaviour every build should check |
| **[Guppy](https://github.com/Quantinuum/guppylang)** (Quantinuum) | Language embedded in Python | Static and [linear](https://docs.quantinuum.com/guppy/language_guide/ownership.html): a qubit cannot be copied, or dropped without saying so | Tests in Python on the results or states of an [emulator](https://docs.quantinuum.com/guppy/api/emulator.html) | HUGR; Selene emulator, Quantinuum hardware | Programs whose control flow depends on measurements |
| **[Q#](https://github.com/microsoft/qdk)** (Microsoft) | Standalone language | Static. Simulators check at run time that a [released qubit](https://learn.microsoft.com/en-us/azure/quantum/user-guide/language/statements/quantummemorymanagement) is `0` | [Unit tests](https://learn.microsoft.com/en-us/azure/quantum/test-quantum-code) at run time, with `Fact` and `CheckOperationsAreEqual` | QIR; simulators, hardware on Azure Quantum | Larger programs, with a debugger and resource estimates |
| **[Silq](https://silq.ethz.ch/)** (ETH Zürich) | Standalone language | Static: a quantum value is consumed, or [uncomputed automatically](https://silq.ethz.ch/overview) where that is safe | The type checker, which also rejects implicit measurements | Built-in simulator; its own HQIR format | Algorithms with quantum conditions and temporary values |
| **[Qrisp](https://www.qrisp.eu/)** (Eclipse, first developed at Fraunhofer FOKUS) | Framework embedded in Python | Typed quantum variables such as `QuantumFloat`, with [automatic uncomputation](https://www.qrisp.eu/reference/index.html) | Python calls, such as [`compare_unitary`](https://www.qrisp.eu/reference/Circuit%20Manipulation/generated/qrisp.QuantumCircuit.compare_unitary.html) for two circuits | OpenQASM and QIR; simulators, hardware of IBM, IQM, AQT and others | Algorithms that calculate with quantum numbers |
| **[MQT QCEC](https://github.com/munich-quantum-toolkit/qcec)** (TU Munich) | Equivalence checker, not a language | None: it takes finished circuits | [Proves or refutes](https://mqt.readthedocs.io/projects/qcec/stable/equivalence_checking.html) that two circuits do the same. It can also end without an answer | Reads Qiskit circuits and OpenQASM; returns a verdict | Checking a compiled circuit against the original |

Licenses: QCLang and Guppy use Apache-2.0, Q# and MQT QCEC use MIT, Silq uses BSL-1.0, and Qrisp uses EPL-2.0.

## When to choose each instead

Only Guppy and Q# were in our [bug contest](../benchmarks/stage3/RESULTS.md). We have not tested the other three against it.

### Guppy

Guppy caught all 20 bugs of the contest. QCLang caught 19, before any fix. Guppy's types are stricter: a qubit has to be measured, discarded or handed on, and this rule stopped the bug that QCLang missed. Guppy also has Toffoli and controlled rotations, `control` and `dagger` for whole blocks, a standard library, and a supported way to Quantinuum's hardware.

Choose it if you work in Python, if your program loops until a measurement succeeds, or if it has to run on a real machine.

### Q#

Q# caught all 20 bugs as well, 19 of them at run time. It has many more gates than QCLang, `Controlled` and `Adjoint` versions of whole operations, and a standard library. Around the language there are a debugger for VS Code, a resource estimator and access to hardware through Azure Quantum.

Choose it for larger programs, for resource estimates, or if you want mature tools more than a check at compile time.

### Silq

Silq is the closest to QCLang: a standalone, statically typed language whose compiler checks how quantum values are used. It goes further than QCLang does. It uncomputes temporary values by itself, an `if` can have a quantum condition, `reverse` turns a function around, and there are quantum integers and generic sizes. QCLang has none of these. It rejects `qif` with an error, and you have to undo helper qubits yourself.

Choose it if your algorithm needs any of them. QCLang's side of the trade is promises and OpenQASM 3 output.

### Qrisp

With Qrisp you write Python and calculate with quantum variables: `a * b` works on two `QuantumFloat`s, Qrisp creates the gates, and `@auto_uncompute` cleans up temporary variables. QCLang is a compiled language of its own and stays close to the gates. It has no quantum numbers. In return, a promise belongs to the function it describes, and the build stops if it is broken. In Qrisp such a check is a call that you write and run.

Choose it for arithmetic, search or optimization on quantum data, or if you want to stay in Python and use hardware of several vendors.

### MQT QCEC

QCEC is not a rival but a tool of another kind for the same question: does this circuit match its specification? There, the specification is a second circuit. QCLang's [`expect same as`](language/promises.md#the-same-as-another-function) asks this about two functions in the source and simulates both completely. QCEC uses decision diagrams and the ZX-calculus, which are made for circuits whose full matrices would be too large.

Choose it to check what a transpiler or optimizer did, to compare circuits from any tool, or for circuits that are too large for a promise.

## When not to use QCLang

* **More than 20 qubits in one promise.** The compiler simulates promises exactly and stops at 20 qubits. `given any` and `same as` need twice the input qubits, so they [reach up to 10](language/promises.md#when-a-promise-is-too-large). A larger promise gets a warning and is not checked.
* **Your own gate definitions.** There is no `gate`, `controlled` or `adjoint`. You can write functions, but not ask for the controlled or inverse version of one. The [built-in gates](language/quantum-operations.md#gates) have at most two controls.
* **Any output other than OpenQASM 3.** There is no OpenQASM 2.0 and no QIR.
* **Real hardware.** `--provider ibm` has never been tried on IBM's live service.
* **The best score in our own contest.** QCLang caught 19 of 20 bugs, Guppy and Q# caught all 20, and QCLang [did not reach its pass mark](../benchmarks/stage3/RESULTS.md). Version 0.3.0 fixes two things that the contest showed: the missed bug (B01) is now a compile error, and the hint that was misleading for B12 is corrected. The score stays at 19, because running known bugs again is not a new contest.
