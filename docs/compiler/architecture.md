# Compiler architecture

![Compilation pipeline](../assets/compiler-pipeline.svg)

## Repository layout

```
compiler/                     crate `qclang_compiler` (library + `qclang` binary)
  build.rs                    embeds the git commit hash (GIT_HASH)
  src/lib.rs                  Compiler::compile_with_stats: the pipeline driver
  src/modules.rs              reads the imports of all files, checks and links them
  src/disk.rs                 finds imported files, and keeps them in the folder of the program or project
  src/project.rs              finds, reads and checks `qclang.toml`; the output of `qclang build`
  src/scaffold.rs             the files that `qclang new` writes
  src/diagnostic.rs           errors and warnings, shown with their source lines
  src/lexer.rs                logos tokenizer, `lex()` returns tokens + errors
  src/parser.rs               recursive-descent parser with error recovery
  src/ast.rs                  AST types
  src/semantics/
    analyzer.rs               types, scopes, returns, call/gate checking
    ownership_checker.rs      affine ownership rules on the AST
    symbols.rs                SymbolTable, TypeRegistry
  src/qir/                    QCLang internal IR (not QIR-Alliance QIR)
    types.rs, operations.rs   ids, values, QirOp, QirGate
    mod.rs                    QirModule/QirFunction/QirBlock, text printer
    builder.rs                AST -> IR: compile-time evaluation, unrolling
    builder/trial.rs          a circuit that runs one function on chosen inputs
    analysis.rs               IR verifier (structure + qubit linearity)
    optimizer.rs              gate cancellation, dead-qubit elimination
  src/codegen/qasm.rs         IR -> OpenQASM 3, statistics, depth
  src/promise.rs              checks `given ... expect ...` with these circuits
  src/simulator.rs            dense statevector simulator (the `local` provider)
  src/statevector.rs          exact results without sampling, one branch per measurement result
  src/execution/              execution providers: local, qiskit-sim, ibm-fake, ibm
    qiskit_bridge.py          embedded Python bridge to Qiskit / IBM Quantum
  src/program.rs              the circuit as a plain list of operations, for drawing and simulating
  src/highlight.rs            splits source lines into tones, for an editor
  src/error.rs                CompilerError (currently unused by the pipeline)
  src/bin/qclang.rs           CLI (clap)
  tests/                      integration tests (see development/testing.md)
std/                          the library: QCLang files that become part of the compiler
runtime/                      placeholder crate, no functionality
wasm/                         crate `qclang-wasm`: the compiler and exact simulator for JavaScript
playground/                   static page that runs `wasm/` in a Web Worker
pyproject.toml, python/       the package for `pip install qclang`: the program in a wheel
benchmarks/stage3/            the bug contest against Guppy and Q# (fixed, do not change)
examples/                     documented examples + golden .qasm files
tests/                        original sample programs, Stage 1 and Stage 2 tests
script/                       docs generators, QASM validator, link checker
```

## Design in one paragraph

QCLang is a *front-end-heavy* compiler. The type system (including affine ownership) is checked on the AST, where diagnostics can point at source. The IR builder then **interprets** all classical code in `main` at compile time and records only quantum operations, producing a single block of explicit qubit/cbit allocations, gates, measurements and `if`s on a measured bit. Because that block is concrete, the verifier can check linearity exactly, the optimizer can reason with simple local rules, and the emitter is a near-direct translation to OpenQASM 3. Any other run-time control of quantum operations, such as a loop that ends when a measurement gives 1, is rejected rather than approximated.

## Driver

`Compiler::compile_with_stats(source, optimize) -> Result<CompilationResult, Vec<String>>`

* Stops at the first phase that reports errors and returns all of that phase's diagnostics.
* `CompilationResult` holds `qasm`, `stats` (qubits, cbits, gates, measurements, depth), the final `ir`, `warnings`, and how many promises were `kept` and `unchecked`.
* The library itself prints nothing. The CLI prints diagnostics and warnings.
* `Compiler::build_files(start, files, optimize, need_main)` compiles a program with several files. `files` is something that finds an imported file: `disk::Folder` for the command line, and `modules::NoFiles` where there is no disk. The functions with only a `source` accept `import std::...`, and answer every import of a file with an error. The result has the texts of all files (`Sources`), which errors need to show their lines.
* `Compiler::build_with_reports` also returns how each promise turned out: kept, broken, unchecked or invalid. `Compiler::circuit` stops before the promises.

## The `cli` feature

The feature `cli` is on by default. It adds the `qclang` binary, `disk`, `project`, `execution`, `simulator` and the crates that only these need. Without it, the library needs no files, processes, clock or random numbers, so it also builds for `wasm32-unknown-unknown`:

```bash
cargo build --lib --no-default-features --target wasm32-unknown-unknown
```

[`wasm/`](../../wasm/README.md) uses it that way.

## Key invariants

| After | Invariant |
|---|---|
| Lexing | Every byte of the source is a token, whitespace/comment, or a reported error |
| Linking | Every function has a name that no other file can take, and every name with `::` belongs to one `pub fn` |
| Semantic analysis | Every expression has a type; every name resolves |
| Ownership check | No *statically resolvable* affine violation |
| IR builder | One block per function; every gate operand is a `QirValue::Qubit`; no classical ops remain |
| IR verifier | Every qubit is allocated before use, never used after measurement, never repeated within a gate |
| Promise check | Every promise holds, or has a warning that it was not checked |
| Optimizer | Verifier invariants still hold (re-checked); see [Optimization](optimization.md) for the semantic guarantees |
| Emitter | Output uses only `stdgates.inc` gates and declared, in-range registers |

## Dependencies

`logos` (lexer), `clap` (CLI), `anstream`, `anstyle` and `unicode-width` (terminal output), `thiserror` (`error.rs`), `serde_json` (`-f json`), `chrono` (build timestamp), `reqwest`, `sha2` and `self_update` (`qclang update`: the download, its checksum, and replacing the program; with the TLS of Windows there, and with `rustls` elsewhere), `tempfile` (private temporary folders), `num-complex` and `rand` (simulator). Without the feature `cli`, only `logos`, `thiserror`, `anstyle` and `unicode-width` are left.
