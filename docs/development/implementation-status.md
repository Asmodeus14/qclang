# Implementation status

Last checked on 2027-01-02 against `master` (version 0.6.0). A feature is marked **Implemented** only if it is lowered correctly end-to-end *and* covered by tests.

Legend: **Implemented** · **Partially implemented** · **Experimental** · **Planned** · **Not implemented**

## Front end

| Feature | Status | Location | Tests | Known limitations |
|---|---|---|---|---|
| Lexer with accurate positions and error reporting | Implemented | `lexer.rs` | `tests/lexer.rs` | ASCII identifiers only; no string escapes; `t.0.1` lexes `0.1` as a float |
| Parser with recovery | Implemented | `parser.rs` | `tests/parser.rs` | indexing only on names; no postfix after a struct literal |
| `&&`, `\|\|` | Implemented | `parser.rs`, `analyzer.rs`, ownership checker, `qir/builder.rs` | `tests/logic.rs`, `tests/golden/logic.qc` | two measured bits need two `if`s; no `&&=`; not in the values of a promise |
| `^`, `++`, `--` operators | Not implemented | `lexer.rs` | — | lexed, rejected by the parser |
| Limits on nesting and expression length | Implemented | `parser.rs`, `MAX_CALL_NESTING` in the builder | `tests/parser.rs`, `tests/lowering.rs`, `wasm/tests/api.rs` | 200 levels, 1,000 operators |
| Tuple destructuring | Not implemented | `parser.rs` | `tests/parser.rs` | reported as unsupported |
| Primitive types, arrays, tuples, structs, aliases | Implemented | `semantics/` | `tests/semantics.rs` | no generics; arrays only of classical types |
| Type checking (conditions, calls, returns, gates) | Implemented | `semantics/analyzer.rs` | `tests/semantics.rs`, `tests/ui` | |
| Definite-return analysis | Implemented | `analyzer.rs` | `tests/semantics.rs` | conservative (ignores loops) |
| Affine: no cloning (moves) | Implemented | `semantics/ownership_checker.rs`, `qir/builder.rs` | `tests/affine.rs` | moves through computed indices are checked by the builder, after unrolling |
| Affine: measurement consumes | Implemented | ownership checker + `qir/analysis.rs` | `tests/affine.rs` | |
| Affine: distinct gate operands | Implemented | ownership checker + builder + verifier | `tests/affine.rs`, `tests/gates.rs` | |
| Affine: branch join | Implemented | ownership checker, builder, verifier | `tests/affine.rs` | a branch that returns does not count afterwards; does not evaluate constant conditions |
| Affine: loops | Implemented | ownership checker + verifier | `tests/affine.rs` | rejects consuming outer values even in 1-iteration loops |
| Gates on a dropped qubit | Implemented | ownership checker | `tests/affine.rs` | not in `main`; a call counts as a use; a helper qubit that is still entangled is found only by a promise |
| Ownership across calls (passing and returning qubits) | Implemented | ownership checker, builder | `tests/affine.rs`, `tests/stage1/` | without `inout`, an element passed as `q[i]` cannot be put back into its register |
| `import`, `pub fn`, several files | Implemented | `modules.rs`, `disk.rs`, `parser.rs` | `tests/modules.rs`, `tests/cli_modules.rs`, `tests/ui`, `examples/modules/` | functions only, no structs or types from other files; files in the folder of the program and below; no packages |
| The library `std` | Partially implemented | `std/`, `modules.rs::STD` | `tests/std_library.rs`, `tests/golden/std_library.qc` | two functions: `gates::ccz` and `states::ghz3` |
| `inout` parameters: the qubit stays with the caller | Implemented | ownership checker, `inline_call` in the builder | `tests/inout.rs`, `tests/ui` | only `qubit` and `qreg[n]`, no structs or tuples |

## Lowering and IR

| Feature | Status | Location | Tests | Known limitations |
|---|---|---|---|---|
| Compile-time evaluation of int/float/bool | Implemented | `qir/builder.rs` | `tests/lowering.rs` | overflow and ÷0 are errors |
| `for` / `qfor` unrolling with step | Implemented | builder | `tests/lowering.rs` | 100,000-iteration budget; `qfor` = `for` |
| `while` with compile-time condition | Implemented | builder | `tests/lowering.rs` | |
| `break` / `continue` / early `return` | Implemented | builder | `tests/lowering.rs` | |
| Constant `if` | Implemented | builder | `tests/lowering.rs` | |
| Measurement-dependent classical code | Partially implemented | builder | `tests/lowering.rs` | accepted with a warning only if quantum-free; not represented in QASM |
| Classical feed-forward (`if (c == 1) { X(q); }`, `else`) | Implemented | `lower_measured_if` in the builder, `QirOp::If` | `tests/lowering.rs`, `tests/affine.rs`, `tests/golden/measured_if.qc`, `tests/stage1/` | tests one bit against 0 or 1 (nest `if`s for more); no measurement-controlled loops with gates |
| `qif` / `qelse` | Not implemented | parsed in `parser.rs` | `tests/ui/fail/qif.qc` | rejected |
| User function calls (inlining) | Implemented | `inline_call` in the builder; recursion check in `semantics/analyzer.rs` | `tests/lowering.rs`, `tests/semantics.rs`, `tests/stage1/` | no recursion; 100,000 calls, 64 deep |
| Local structs/tuples holding qubits | Implemented | builder | `tests/lowering.rs` | |
| Register broadcast for 1-qubit gates | Implemented | builder | `tests/lowering.rs` | |
| Measurement into cbit array slots | Implemented | builder | `tests/lowering.rs` | requires `mut` |
| Internal IR with explicit qubit/cbit ids | Implemented | `qir/` | `tests/lowering.rs` | single block, with `If` for measured conditions; other classical/control-flow ops defined but unused |
| IR text dump (`-f qir`) | Implemented | `qir/mod.rs::to_text` | `tests/lowering.rs`, `tests/cli.rs` | no parser; format not stable |
| IR verifier | Implemented | `qir/analysis.rs` | `tests/affine.rs`, `tests/ui` | one block, plus the blocks inside `If` |
| Source locations in IR (line:column per op, qubit source names) | Implemented | `qir/mod.rs` (`QirBlock::locs`, `QirFunction::qubit_names`) | `tests/lowering.rs`, `tests/affine.rs` | parser `Span::start/end` still count tokens; `diagnostic.rs` turns them into text ranges; each span knows its file |
| Promises: percentages, exact states, `same as`, `given any`, `exactly` | Implemented | `promise.rs`, `qir/builder/trial.rs` | `tests/expect.rs`, `tests/stage2.rs`, `tests/cli.rs`, `tests/ui` | up to 20 qubits, 10 input qubits for every input at once; larger ones get a warning; not on `main` |
| QIR-Alliance (LLVM) QIR import/export | Not implemented | — | — | the `qir/` module is unrelated |

## Optimizer

| Feature | Status | Location | Tests | Known limitations |
|---|---|---|---|---|
| Adjacent inverse-gate cancellation | Implemented | `qir/optimizer.rs` | `tests/optimizer.rs` (randomized equivalence) | no commutation |
| Dead-qubit elimination | Implemented | `qir/optimizer.rs` | `tests/optimizer.rs` | preserves measured distribution only; skipped without measurements |
| Constant folding | Implemented (in the builder) | `qir/builder.rs` | `tests/lowering.rs` | |
| Rotation merging, commutation, gate fusion, routing | Planned | — | — | |

## Backend

| Feature | Status | Location | Tests | Known limitations |
|---|---|---|---|---|
| OpenQASM 3 emission | Implemented | `codegen/qasm.rs` | `tests/golden.rs`, Qiskit script | |
| A register for each variable (ST-1) | Implemented | `codegen/registers.rs`, `qir/builder.rs` | `tests/registers.rs`, `tests/golden.rs` | a declaration in a loop makes a register in each round |
| Gates `h x y z s t rx ry rz cx swap` | Implemented | all layers | `tests/gates.rs`, `tests/golden.rs`, `tests/execution.rs` | |
| Gates `sdg tdg sx p cy cz ch cp crx cry crz ccx cswap` | Implemented | all layers | the same | a function of the same name replaces them |
| `U(θ, φ, λ, q)` | Implemented | all layers up to `qir/operations.rs` | `tests/gates.rs`, `tests/golden/u_gate.qc`, Qiskit script | written as `p ry p`; no `CU`; a function of the same name replaces it |
| `PI` | Planned (ST-4) | — | — | |
| Statistics and depth | Implemented | codegen | `tests/lowering.rs`, `tests/cli.rs` | |
| Comparison with Qiskit | Implemented | `tests/stage1/` | itself | runs in CI, together with `script/validate_qasm.py` |
| OpenQASM 3 loops, `def`, `barrier`, `reset`, custom `gate` | Not implemented | — | — | |
| OpenQASM 2 | Not supported | — | — | replaced by OpenQASM 3 |

## Runtime and tools

| Feature | Status | Location | Tests | Known limitations |
|---|---|---|---|---|
| Built-in simulator (`--provider local`, `--simulate`) | Implemented | `simulator.rs`, `execution/mod.rs` | `tests/execution.rs`, `tests/cli.rs` | no seed, no noise, dense 2ⁿ |
| Exact simulation of every measurement result | Implemented | `statevector.rs` | `src/statevector.rs` | used by promises; 2^20 amplitudes over all branches, 2^30 changes in total |
| Qiskit ideal simulation (`--provider qiskit-sim`) | Implemented | `execution/`, `qiskit_bridge.py` | `tests/execution.rs` (when `QCLANG_PYTHON` set) | needs Python + qiskit + qiskit-qasm3-import |
| Noisy IBM device models (`--provider ibm-fake`) | Implemented | `execution/`, `qiskit_bridge.py` | `tests/execution.rs` (when `QCLANG_PYTHON` set) | also needs qiskit-ibm-runtime + qiskit-aer |
| IBM Quantum hardware (`--provider ibm`, `job`, `backends`) | Experimental: never run against the live service | `execution/`, `qiskit_bridge.py` | `tests/ibm.rs`, with a stand-in for IBM's SDK | needs an IBM Quantum account; shares the transpile/submit code with `ibm-fake` |
| Other hardware vendors (IonQ, Braket, Azure) | Planned | — | — | |
| `runtime` crate | Not implemented | `runtime/` | builds in CI | placeholder; execution lives in `compiler/src/execution/` |
| CLI: compile, check, run, test, info, capabilities, version, benchmark, repl | Implemented | `bin/qclang.rs` | `tests/cli.rs` | `repl` is single-line |
| Diagnostics with source lines, carets and hints | Implemented | `diagnostic.rs` | `diagnostic.rs`, `tests/cli.rs` | |
| CLI: update | Implemented | `update.rs`, `bin/qclang.rs` | `update.rs`, `bin/qclang.rs`, `tests/update.rs` | the tests use a local server; a real update from GitHub is only tested by hand (2026-12-29, Windows and Linux) |
| CI for tests | Implemented | `.github/workflows/ci.yml` | — | runs on every branch and pull request, with separate jobs for the Stage 1 score, the Stage 2 pass mark, and WebAssembly with the playground |
| Python package (`pip install qclang`) | Implemented, on [PyPI](https://pypi.org/project/qclang/) | `pyproject.toml`, `python/` | `python/test_wheel.py` | wheels for Windows and Linux on x86-64; no source package |
| Release workflow | Implemented | `.github/workflows/release.yaml` | a pull request that changes the packages builds everything without publishing | the Linux archive, but not the wheel, needs GitHub's `ubuntu-22.04`, which goes away in April 2027 ([#9](https://github.com/Asmodeus14/qclang/issues/9)) |
| WebAssembly build (`check_and_compile`, `simulate`) | Implemented | `wasm/` | `wasm/tests/api.rs`, `wasm/parity.mjs` | needs its own build step |
| Playground in the browser | Implemented | `playground/`, `.github/workflows/pages.yml` | `playground/tests/` | CI tests it in Chrome only; one file, so it can import `std` but no other file |
| Five lessons in the playground | Implemented | `playground/src/lessons/` | `lessons.rs`, `playground/tests/` | |
| Projects (`qclang.toml` with `name`, `version` and `main`; `qclang new` and `qclang build`) | Implemented | `project.rs`, `disk.rs`, `scaffold.rs` | `tests/project.rs`, `tests/new_build.rs` | `main`, `new` and `build` are newer than 0.5.1; `[dependencies]` and `qclang fetch` are planned; `check`, `test` and `run` need the name of a file or a folder |
| LSP, editor plugins, packages from other projects | Planned | — | — | |
