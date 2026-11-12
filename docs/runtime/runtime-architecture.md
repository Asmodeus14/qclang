# Runtime architecture

## Current state

| Component | Location | Status |
|---|---|---|
| `qclang-runtime` crate | `runtime/` | **Placeholder.** It builds and re-exports the compiler version, and has no other functionality. |
| Statevector simulator | `compiler/src/simulator.rs` | **Experimental.** Used by `qclang run --simulate`. |
| Hardware / cloud execution | none | **Not implemented** |

Earlier documentation described a "Phase 2.1 quantum runtime" and execution of QIR modules. That overstated what existed: the runtime crate was empty and its manifest did not resolve. The manifest now builds, and the crate is documented as a placeholder.

## The experimental simulator

`Simulator::execute(&QirModule)` runs the verified IR of `main`:

* **State:** a dense vector of 2ⁿ complex amplitudes. Qubit *k* is bit *k* of the basis index. Memory grows as 16·2ⁿ bytes, so roughly 20–25 qubits is the practical limit.
* **Allocation:** each `AllocQubit` doubles the state. `|1>` initialisation applies X.
* **Gates:** H, X, Y, Z, S, S†, T, T†, RX, RY, RZ, CNOT and SWAP. Any other gate is an error.
* **Measurement:** samples an outcome with `rand` and collapses and renormalises the state. Each run is **one shot**; the log shows the outcome of each measurement.
* **No noise model, no shots/counts aggregation, no seeding option.**

```bash
qclang run examples/bell.qc --simulate
```

The simulator is useful for smoke-testing small programs. It is not a substitute for a validated simulator. The test suite verifies emitted QASM with an independent simulator and with Qiskit instead (see [Testing](../development/testing.md)).

## Intended direction

A real runtime would separate three concerns, as described in the [roadmap](../development/ROADMAP.md):

1. **Compiler backends** produce artifacts (OpenQASM 2/3, possibly QIR-Alliance QIR).
2. **Execution providers** submit artifacts to simulators or hardware (e.g. through Qiskit or vendor SDKs), and handle credentials, queues and results.
3. **Host-side classical code** consumes results.

None of these provider integrations exist today.
