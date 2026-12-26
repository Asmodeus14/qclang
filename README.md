<img width="849" height="383" alt="QCLang banner" src="https://github.com/user-attachments/assets/fdf3d4da-0f6c-4186-9a69-a7a67f8a8ad0" />

# QCLang

**A small, statically typed quantum programming language whose compiler enforces the no-cloning theorem at compile time and emits OpenQASM 3.**

![License](https://img.shields.io/badge/license-Apache%202.0-blue.svg)
![Version](https://img.shields.io/badge/version-0.2.2-green.svg)
![Target](https://img.shields.io/badge/target-OpenQASM%203-6b4fd8.svg)

QCLang combines Rust-flavoured syntax with an **affine type discipline for qubits**: a qubit can be moved but never copied, and a measured qubit is consumed. The compiler checks this before any circuit is produced. Classical code such as loops, conditionals and arithmetic runs *at compile time*, and the result is a flat, verified quantum circuit.

```rust
fn main() -> int {
    qubit q = |0>;
    let r: cbit = measure(q);
    X(q);                     // error: Qubit 'q' used after measurement (measured at line 3)
    return 0;
}
```

## Why it is interesting

* **Quantum safety in the type system.** Cloning a qubit, using it after measurement, measuring it twice, or passing the same qubit twice to one gate are all compile-time errors. Branches and loops are taken into account. See [Affine ownership](docs/language/affine-ownership.md).
* **Two-layer checking.** An AST-level ownership checker gives source-located errors. An IR verifier then re-checks linearity *exactly* on the unrolled circuit, which catches cases such as `measure(q[i])` in two loops.
* **Honest compilation.** Anything the compiler cannot lower faithfully yet (`qif`, loops that repeat gates until a measurement gives some result) is rejected with an error that names the construct. Nothing is silently dropped.
* **Promises that are checked.** `given 00 expect 00: 50%, 11: 50%` states what a function does. Every build simulates it exactly and fails if it does something else. `given any` covers all inputs in one check. See [Promises](docs/language/promises.md).
* **Verified optimizations.** `-O` performs inverse-gate cancellation and dead-qubit elimination. Both passes are tested for equivalence with an independent statevector simulator on randomized circuits.
* **Runs on real quantum hardware.** `qclang run prog.qc --provider ibm` transpiles the circuit for an IBM Quantum device, submits it and prints the measured counts. `--provider ibm-fake` previews the same run on a noisy local model of the device.

## Current status (v0.2.2)

| Area | Status |
|---|---|
| Lexer, parser, type checker | Implemented |
| Affine ownership checking | Implemented (AST + IR level) |
| Compile-time evaluation, loop unrolling, constant `if` | Implemented |
| `if`/`else` on a measurement result | Implemented as a real OpenQASM 3 `if`; tests one bit at a time |
| User function calls | Implemented by inlining; recursion is an error |
| Promises (`given ... expect ...`) | Implemented: percentages, exact states, `same as` another function; up to 20 qubits |
| OpenQASM 3 backend: `h x y z s t rx ry rz cx swap` | Implemented; output validated with Qiskit through `qiskit-qasm3-import` |
| Optimizer (`-O`) | Implemented: 2 passes |
| Execution: built-in simulator, Qiskit simulator, noisy IBM device models | Implemented (`qclang run --provider local\|qiskit-sim\|ibm-fake`) |
| Execution on real IBM Quantum hardware | Implemented (`--provider ibm`; needs Python, Qiskit and an IBM Quantum account) |
| `qif`, loops controlled by a measurement | Rejected with an error (planned) |
| QIR-Alliance QIR, non-IBM hardware | Not implemented |
| WebAssembly build of the compiler and exact simulator | Implemented in [`wasm/`](wasm/README.md) |
| Playground in the browser, with five lessons | Implemented in [`playground/`](playground/README.md), published at [asmodeus14.github.io/qclang](https://asmodeus14.github.io/qclang/) |
| `runtime/` crate | Placeholder (execution lives in `compiler/src/execution/`) |

The full table is in [docs/development/implementation-status.md](docs/development/implementation-status.md).

## Architecture

<p align="center"><img src="docs/assets/compiler-pipeline.svg" alt="QCLang compilation pipeline" width="640"></p>

"QIR" in the source tree (`compiler/src/qir/`) is QCLang's **own internal IR**. It is *not* the QIR Alliance / LLVM Quantum Intermediate Representation. See [Compiler architecture](docs/compiler/architecture.md).

## Example: a Bell pair

[`examples/bell.qc`](examples/bell.qc):

```rust
fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;

    H(a);        // a -> (|0> + |1>) / sqrt(2)
    CNOT(a, b);  // entangle: (|00> + |11>) / sqrt(2)

    let ra: cbit = measure(a);   // measurement consumes `a`
    let rb: cbit = measure(b);   // ... and `b`

    return 0;
}
```

## Installation

From source (requires a recent stable Rust toolchain):

```bash
git clone https://github.com/Asmodeus14/qclang.git
cd qclang
cargo install --path compiler      # installs the `qclang` binary
```

Prebuilt Linux and Windows binaries for tagged versions are on [GitHub Releases](https://github.com/Asmodeus14/qclang/releases). See [Installation](docs/getting-started/installation.md).

## Compiling

```bash
qclang compile examples/bell.qc --show     # writes examples/bell.qasm
qclang compile examples/bell.qc -O         # with optimizations
qclang compile examples/bell.qc -f json    # statistics + QASM as JSON
qclang check   examples/invalid/*.qc       # same errors as compile, writes no files
```

Generated OpenQASM (this is the exact content of [`examples/bell.qasm`](examples/bell.qasm)):

```qasm
// Generated by QCLang (OpenQASM 3 backend)
OPENQASM 3.0;
include "stdgates.inc";

qubit[2] q;
bit[2] c;

h q[0];
cx q[0], q[1];
c[0] = measure q[0];
c[1] = measure q[1];
```

<p align="center"><img src="docs/assets/bell-circuit.svg" alt="Bell circuit drawn from the compiled QASM" width="420"></p>

<p align="center"><img src="docs/assets/cli-affine-error.svg" alt="Real qclang output for two affine-ownership errors" width="720"></p>

## Running it

```bash
qclang run examples/bell.qc --provider local --shots 1000      # built-in simulator
qclang run examples/bell.qc --provider ibm-fake                # noisy model of an IBM device (local)
qclang run examples/bell.qc --provider ibm                     # real IBM Quantum hardware
```

The hardware providers go through Qiskit (Python), which transpiles the circuit to the device's native gates. See [Running on IBM Quantum hardware](docs/runtime/ibm-quantum.md) for setup (`pip install qiskit qiskit-qasm3-import qiskit-ibm-runtime` and an IBM Quantum account).

## Documentation

| | |
|---|---|
| [Getting started](docs/getting-started/quickstart.md) | Install, compile, first program |
| [Language](docs/language/syntax.md) | Syntax, types, affine ownership, control flow, gates |
| [Compiler](docs/compiler/architecture.md) | Pipeline, IR, optimizations, code generation |
| [CLI](docs/cli/commands.md) | Every `qclang` command and flag |
| [IBM Quantum](docs/runtime/ibm-quantum.md) | Running programs on real quantum hardware |
| [Development](docs/development/testing.md) | Testing, contributing, audit, status, roadmap |
| [Documentation index](docs/README.md) | Everything else |

## Roadmap

The next batch of work is defined in [NEXT_STEPS.md](docs/development/NEXT_STEPS.md):

1. ~~Source spans in the IR~~ (done).
2. Named registers in the output.
3. ~~Function inlining with ownership transfer~~ (done).
4. ~~Classical feed-forward (`if (c == 1)`)~~ (done).
5. More gates and constants.
6. An IR text format with golden tests.
7. A commutation-aware optimizer.
8. ~~An OpenQASM 3 emitter~~ (done; it replaced the OpenQASM 2.0 one).

The longer-term research plan is in [ROADMAP.md](docs/development/ROADMAP.md).

## Contributing

Contributions are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) and the [testing guide](docs/development/testing.md). Before opening a PR, run:

```bash
cd compiler && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

## License

Apache License 2.0. See [LICENSE](LICENSE) and [NOTICE.md](NOTICE.md).
