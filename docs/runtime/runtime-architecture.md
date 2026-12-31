# Runtime architecture

Compiling and executing are separate steps. The compiler turns a `.qc` program into OpenQASM 3. An **execution provider** takes that circuit and runs it. Generating QASM never executes anything by itself.

```
qclang run prog.qc --provider <P> [--backend DEVICE] [--shots N]
          │
          ├─ compile ──▶ verified IR + OpenQASM 3
          │
          └─ execute (compiler/src/execution/)
               ├─ local       built-in statevector simulator (Rust, no dependencies)
               └─ Python bridge (qiskit_bridge.py, embedded in the binary)
                    ├─ qiskit-sim   Qiskit StatevectorSampler (ideal, local)
                    ├─ ibm-fake     transpile + SamplerV2 on a noisy local model of an IBM device
                    └─ ibm          transpile + SamplerV2 on IBM Quantum hardware (Qiskit Runtime, untested)
```

## Providers

| Provider | Runs on | Noise | Needs | Status |
|---|---|---|---|---|
| `local` | QCLang's dense statevector simulator | none | nothing | Implemented |
| `qiskit-sim` | Qiskit `StatevectorSampler` | none | Python + `qiskit`, `qiskit-qasm3-import` | Implemented, tested; Qiskit's sampler cannot run an `if` on a measurement result, which is reported as an error |
| `ibm-fake` | Qiskit Aer, using a calibrated model of a real IBM device | device model | + `qiskit-ibm-runtime`, `qiskit-aer` | Implemented, tested |
| `ibm` | IBM Quantum hardware | real | + `qiskit-ibm-runtime`, IBM Quantum account | Experimental: never tried on IBM's live service. Shares most of its code with `ibm-fake` |

There is no default. Without `--provider`, `qclang run` compiles the program and prints its size, but executes nothing.

Setup and usage for the IBM providers: **[Execution on IBM Quantum](ibm-quantum.md)**.

All providers report results the same way: `counts` maps bit strings of all classical bits to numbers of shots. The first bit is the [rightmost digit](execution-model.md#bit-order), as in Qiskit. `qclang run` prints them as a histogram and saves them to `<file>.counts.json`.

![qclang run --provider local](../assets/cli-run-local.svg)

## The Python bridge

* Embedded with `include_str!`, so there is nothing extra to install or locate. Each run writes it to a private temporary folder and removes it at the end.
* Run with `$QCLANG_PYTHON`, or else with the Python that [the configuration page](../cli/configuration.md#which-python) describes.
* Protocol: command-line arguments select the command; OpenQASM is sent on stdin; progress messages go to stderr (shown to the user); the last stdout line is a JSON object, `{"error": ...}` on failure.
* The API key comes from a saved account or from `QISKIT_IBM_TOKEN`, and is never on a command line. API keys are not printed. The CRN of an instance contains the ID of your account, and IBM's SDK writes it into some errors and log messages; the bridge shows it as `crn:***`. Up to version 0.5.0, these messages showed the CRN.

Why Python rather than calling IBM's REST API from Rust: hardware jobs must be transpiled to the device's native gates and qubit connectivity, and Qiskit's transpiler is the maintained, device-aware implementation. Re-implementing it in Rust would be large and error-prone. See design decision D8 in [design-decisions.md](../research/design-decisions.md).

## The built-in simulator (`local`)

`compiler/src/simulator.rs`:

* **State:** a dense vector of 2ⁿ complex amplitudes. Qubit *k* is bit *k* of the basis index. Memory grows as 16·2ⁿ bytes, so roughly 20–25 qubits is the practical limit.
* **Gates:** every [gate of the language](../language/quantum-operations.md#gates). `|1>` initialisation is applied as X.
* **Measurement:** sampled with `rand`, followed by collapse and renormalisation. `--provider local --shots N` re-runs the circuit N times on fresh states. `--simulate` prints a one-shot measurement log.
* **No noise model, no seeding option.**

## The `runtime/` crate

`runtime/` is still a placeholder. Execution lives in the compiler crate (`compiler/src/execution/`) because the `qclang` binary is built from that crate, and a separate crate that depends on the compiler cannot also be used by its binary. Moving providers into `runtime/` would require splitting the CLI into its own crate. That is tracked in the [roadmap](../development/ROADMAP.md).
