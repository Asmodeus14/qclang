# QCLang documentation

QCLang is a quantum programming language that checks what your code promises. You write what a function should do right next to it, and the compiler simulates it exactly on every build:

```rust
fn bell(q: qreg[2]) -> qreg[2]
    given 00 expect |00> + |11>
{
    H(q[0]);
    CNOT(q[0], q[1]);
    return q;
}

fn main() -> int { return 0; }
```

The build stops if the function does something else. Programs compile to OpenQASM 3.

Everything here describes the `master` branch. The [latest release](https://github.com/Asmodeus14/qclang/releases/latest) is version 0.4.1.
Where a feature is parsed but not compiled, or is only planned, the page says so.

## Getting started
- [Playground](https://asmodeus14.github.io/qclang/playground/): write and run programs in the browser, with five lessons
- [Installation](getting-started/installation.md): `pip install qclang`, a download, or a build from source
- [Quickstart](getting-started/quickstart.md): compile and inspect your first program in two minutes
- [Your first quantum program](getting-started/first-quantum-program.md): a guided walk through a Bell-pair program and its errors

## Language
- [Syntax](language/syntax.md): the complete grammar, by example
- [Type system](language/type-system.md): types, conversions, structs, tuples, aliases
- [Affine ownership](language/affine-ownership.md): no cloning, measurement consumes, how branches and loops are handled
- [Promises](language/promises.md): `given ... expect ...`, checked by the compiler on every build
- [Classical control flow](language/classical-control-flow.md): compile-time evaluation, unrolling, and what is rejected
- [Quantum operations](language/quantum-operations.md): qubits, registers, gates, measurement
- [Modules](language/modules.md): programs with several files, `pub fn` and `qclang.toml` (not in a release yet)
- [The library `std`](language/standard-library.md): functions that come with the compiler (not in a release yet)

## Compiler
- [Architecture](compiler/architecture.md): source tree and design
- [Compilation pipeline](compiler/compilation-pipeline.md): every phase and its diagnostics
- [Intermediate representation](compiler/intermediate-representation.md): QCLang's internal IR (not QIR-Alliance QIR)
- [Optimization](compiler/optimization.md): passes, guarantees and how they are tested
- [Code generation](compiler/code-generation.md): the OpenQASM 3 emitter

## Runtime
- [Runtime architecture](runtime/runtime-architecture.md): execution providers (built-in simulator, Qiskit, IBM devices)
- [QCLang for Qiskit users](runtime/qiskit.md): load a compiled circuit in Qiskit, run it on Qiskit's simulators, and two surprises
- [Execution on IBM Quantum](runtime/ibm-quantum.md): local models of IBM devices, and the untested path to real hardware
- [Execution model](runtime/execution-model.md): what a compiled program means, and how to run it elsewhere

## CLI
- [Commands](cli/commands.md): every `qclang` subcommand and flag
- [Configuration](cli/configuration.md): environment, colour, exit codes

## Browser
- [Playground and lessons](../playground/README.md): how the playground works, and how to change it
- [WebAssembly build](../wasm/README.md): the compiler and the exact simulator for JavaScript

## Bug contest
- [Results](../benchmarks/stage3/RESULTS.md): 20 real quantum bugs in QCLang, Guppy and Q#. QCLang caught 19, the others all 20
- [Rules](../benchmarks/stage3/README.md): how the bugs were chosen, and one command that repeats everything

## Development
- [Documentation site](../website/README.md): how these pages become a website
- [Implementation status](development/implementation-status.md): a feature-by-feature table
- [Testing](development/testing.md): test suites, golden files, QASM validation
- [Contributing](development/contributing.md): workflow and conventions
- [Roadmap](development/ROADMAP.md) and [next steps](development/NEXT_STEPS.md)
- [RFC: modules and a standard library](development/rfc-stdlib-and-modules.md): modules work on `master`, and most of the library is still a plan
- [RFC: QCLang 1.0 as a standalone language](development/rfc-standalone-v1-architecture.md): a proposal for the milestones up to 1.0. Modules are the first part that works
- History, not updated: the [audit](development/INITIAL_AUDIT.md) and the [report](development/FINAL_REPORT.md) of November 2026

## Research notes
- [Related work](related-work.md): QCLang next to Guppy, Q#, Silq, Qrisp and MQT QCEC, and when to use one of them instead
- [Design decisions](research/design-decisions.md)
- [Quantum semantics](research/quantum-semantics.md)
