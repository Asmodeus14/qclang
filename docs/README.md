# QCLang documentation

Everything here describes **QCLang 0.2.2** as it is implemented in this repository.
Where a feature is parsed but not compiled, or is only planned, the page says so.

## Getting started
- [Installation](getting-started/installation.md): build from source or use a release binary
- [Quickstart](getting-started/quickstart.md): compile and inspect your first program in two minutes
- [Your first quantum program](getting-started/first-quantum-program.md): a guided walk through a Bell-pair program and its errors

## Language
- [Syntax](language/syntax.md): the complete grammar, by example
- [Type system](language/type-system.md): types, conversions, structs, tuples, aliases
- [Affine ownership](language/affine-ownership.md): no cloning, measurement consumes, how branches and loops are handled
- [Promises](language/promises.md): `given ... expect ...`, checked by the compiler on every build
- [Classical control flow](language/classical-control-flow.md): compile-time evaluation, unrolling, and what is rejected
- [Quantum operations](language/quantum-operations.md): qubits, registers, gates, measurement

## Compiler
- [Architecture](compiler/architecture.md): source tree and design
- [Compilation pipeline](compiler/compilation-pipeline.md): every phase and its diagnostics
- [Intermediate representation](compiler/intermediate-representation.md): QCLang's internal IR (not QIR-Alliance QIR)
- [Optimization](compiler/optimization.md): passes, guarantees and how they are tested
- [Code generation](compiler/code-generation.md): the OpenQASM 3 emitter

## Runtime
- [Runtime architecture](runtime/runtime-architecture.md): execution providers (built-in simulator, Qiskit, IBM devices)
- [Running on IBM Quantum hardware](runtime/ibm-quantum.md): setup, usage, costs, troubleshooting
- [Execution model](runtime/execution-model.md): what a compiled program means, and how to run it elsewhere

## CLI
- [Commands](cli/commands.md): every `qclang` subcommand and flag
- [Configuration](cli/configuration.md): environment, colour, exit codes

## Development
- [Initial audit](development/INITIAL_AUDIT.md): the state of the repository before stabilization
- [Final report](development/FINAL_REPORT.md): what the stabilization pass changed and verified
- [Implementation status](development/implementation-status.md): a feature-by-feature table
- [Testing](development/testing.md): test suites, golden files, QASM validation
- [Contributing](development/contributing.md): workflow and conventions
- [Roadmap](development/ROADMAP.md) and [next steps](development/NEXT_STEPS.md)

## Research notes
- [Design decisions](research/design-decisions.md)
- [Quantum semantics](research/quantum-semantics.md)

## Images
All images in [`assets/`](assets) are generated from the real compiler by
[`script/docs/gen_diagrams.py`](../script/docs/gen_diagrams.py) (diagrams) and
[`script/docs/capture_cli.py`](../script/docs/capture_cli.py) (terminal captures).
Rebuild the release binary, then run both scripts to regenerate them.
