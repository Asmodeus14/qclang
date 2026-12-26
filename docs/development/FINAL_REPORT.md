# QCLang stabilization: final engineering report

> **Historical document.** This is the report of 12 November 2026 and is not updated. Test counts, OpenQASM 2.0 output and open problems have changed since. For today, see the [implementation status](implementation-status.md), the [roadmap](ROADMAP.md) and the [changelog](../../CHANGELOG.md).

| | |
|---|---|
| Date | 2026-11-12 |
| Base commit | `83b1185` on `master` (clean working tree at start) |
| Result | All changes are **uncommitted** in the working tree. Nothing was committed, pushed, tagged or released. |
| Size | 134 files changed (+10,218 / −3,763 lines, including a one-off `cargo fmt` of the whole crate), 97 new files, 4 deleted |
| Toolchain | rustc/cargo 1.99.1, Windows 11 x86_64 (MSVC) |

## 1. Original repository condition

QCLang compiled straight-line gate sequences in `main` correctly, but **silently miscompiled most other programs** while exiting with status 0. Its central claim, affine quantum safety, was not enforced at all: the ownership checker was never called. The test suite contained 0 tests, and `qclang test` printed a fabricated PASS table. Documentation described features (`qif`/`qfor`, constant folding, use-after-measure blocking, `-f json`, a runtime) that did not work. Full details: [INITIAL_AUDIT.md](INITIAL_AUDIT.md).

## 2. Initial audit findings (summary)

* **Miscompilations:** RX/RY/RZ always angle 0. `if`/`else` emitted both branches. `qfor`/`qif` bodies dropped. `range` step ignored. Register-wide gates dropped. All functions merged into one circuit. Struct/tuple qubit operations dropped. `-O` deleted measurement-free circuits.
* **Type-safety holes:** no cloning, use-after-measure or double-measure checks; `H(5)` accepted; `CNOT(q,q)` emitted invalid QASM.
* **Front end:** lexical errors ignored; off-by-one line numbers; `true`/`false` unrecognised; parser recovery skipped the next function; tuple destructuring discarded.
* **CLI:** exit code 0 on failure; output formats all wrote QASM; fake `test`; invalid `benchmark`; wrong license string.
* **Repo:** runtime crate did not build; `.gitignore` did not ignore `target/`; clippy failed; 1,290 formatting diffs.

## 3. Changes performed

**Compiler**
* `lexer.rs`: new `lex()` returning tokens and errors, with exact incremental positions; `true`/`false` keywords; overflow and unterminated-string errors.
* `parser.rs`: correct item-level recovery; errors for top-level statements and tuple destructuring; EOF errors at the last token; Rust-style no-struct-literal rule in conditions; boolean literals.
* `semantics/analyzer.rs`: rewritten in place with condition, call, return, gate-operand, angle, index-assignment and definite-return checks; order-independent function signatures; cbit/int compatibility; single error per duplicate.
* `semantics/ownership_checker.rs`: rewritten and **wired into the pipeline**: path-based move/measure tracking, branch joins, loop rule, distinct operands.
* `qir/builder.rs`: rewritten as a compile-time evaluator: scoped values, folding, unrolling with step/break/continue/return, constant `if`, register broadcast, measurement into cbit slots, local structs/tuples. Run-time control of quantum ops, user calls and `qif` are now explicit errors; only `main` is lowered.
* `qir/operations.rs`, `qir/mod.rs`: explicit qubit/cbit ids on allocation; real angles; IR text printer.
* `qir/analysis.rs`: real verifier (structure and linearity on concrete qubits), run before and after optimization.
* `qir/optimizer.rs`: nested cancellation; dead-qubit elimination skipped without measurements; passes iterated to a fixed point; empty stubs removed.
* `codegen/qasm.rs`: rewritten. It emits `main` only, sizes registers to real allocations, treats anything inexpressible as an error, and computes real depth.
* `simulator.rs`: `|1>` initialisation; Y, Z, S, S†, T, T†, RX, RY, RZ, SWAP.
* `lib.rs`: new pipeline, warnings returned instead of printed, single version source.
* `bin/qclang.rs`: exit codes, real output formats, real `test` runner, corrected `info`/`benchmark`/`capabilities`.
* Removed: `src/main.rs` (`qclang-test` demo binary) and `src/ir.rs` (unused legacy IR). Both remain in git history.

**Repository:** fixed `runtime/Cargo.toml`; placeholder crate docs; `.gitignore`; `build.rs` paths; `.github/workflows/ci.yml`; `examples/`; regenerated `tests/*.qasm`; removed the incorrect `tests/teleport.qasm` and `tests/structs.qasm`, and annotated those two programs as expected failures (`tests/README.md`).

## 4. Architecture observations

* The compiler is **front-end-heavy by necessity**: OpenQASM 2.0 has no classical control, so the correct strategy is compile-time evaluation followed by a flat, verifiable circuit. The original builder tried to keep control flow and lost it silently.
* The `qir/` module name collides with the QIR Alliance standard. The IR also defines ~15 operation kinds that nothing produces. Both are addressed in [NEXT_STEPS](NEXT_STEPS.md).
* Parser spans count tokens, not bytes, and the IR has no spans. Diagnostics after lowering therefore lack source positions. This is the most visible remaining quality gap.
* There is no root Cargo workspace, and the release workflow depends on that layout.

## 5. Bugs fixed

All 24 bugs in the audit table (B1–B24) are fixed, plus the code-reading findings listed in the audit's §4. Each fix has a regression test (marked `// Regression:` in `compiler/tests/`). Three more bugs were found and fixed during the work:

* top-level statements were silently skipped by the parser;
* dead-qubit elimination ran before cancellation, so a cancelled `CNOT` pair could keep a dead qubit "live";
* `qclang test` ignored the `.O.qc` golden convention.

Programs that the old compiler "compiled" but the new one rejects, by design: `tests/teleport.qc` (an affine violation: `bob` is moved into `teleport()` and then measured; it also needs feed-forward) and `tests/structs.qc` (needs function inlining).

## 6. Tests and verification results

Run on the final working tree:

| Check | Result |
|---|---|
| `cargo fmt --check` (compiler) | pass |
| `cargo clippy --all-targets --all-features -- -D warnings` (compiler) | pass, no `allow` attributes added |
| `cargo test` (compiler) | **148 passed, 0 failed** across 9 test crates (lexer 15, parser 16, semantics 31, affine 21, lowering 28, optimizer 11, golden 3, ui 2, cli 21) |
| `cargo build --release` | pass, 0 warnings |
| `cargo build` / `cargo clippy -D warnings` (runtime) | pass / pass |
| `qclang test tests` | 7 passed, 0 failed |
| `qclang test examples` | 5 passed |
| `qclang test examples/invalid` | 3 passed (all rejected as expected) |
| `qclang test compiler/tests/ui/fail` | 20 passed (all rejected as expected) |
| `qclang test compiler/tests/golden` | 5 passed |
| `script/validate_qasm.py` (Qiskit 2.6.2, `qiskit.qasm2`) | 15 files parsed, 3 statevector checks, **0 failures** |
| Optimizer equivalence (independent simulator) | 400 randomized circuits, 0 mismatches. A deliberately wrong rule (`T·T` cancels) is detected. |
| `script/check_links.py` | all relative links, anchors and image paths resolve (see below) |

**Not verified:** `qclang update` (needs network; only `--help` was exercised); the CI workflow has not run on GitHub yet; the Linux build was not run locally (only Windows). The captures and diagrams were produced on Windows 11.

## 7. Documentation improvements

* A new `docs/` tree with 27 pages: getting started (3), language (5), compiler (5), runtime (2), CLI (2), development (8), research (2) and an index.
* Rewritten `README.md`; `CLI.md` and `SYNTAX.md` turned into pointers so old links still work; corrected `CONTRIBUTING.md`.
* `CHANGELOG.md`: new `[Unreleased]` section. Historical entries are preserved, with dated corrections where they overstated behaviour.
* Every page states what is implemented, experimental, rejected or planned. QCLang's internal IR is consistently distinguished from QIR-Alliance QIR, and compilation is consistently distinguished from execution.

## 8. Visual assets created

All in `docs/assets/`, generated by scripts so they can be reproduced:

| Asset | Source |
|---|---|
| `compiler-pipeline.svg` | `script/docs/gen_diagrams.py`: real stages only; optimizer marked optional; simulator and runtime in a separate lane |
| `ir-lowering.svg` | the same script, built from real `-f qir` and QASM output of `examples/bell.qc` (it asserts the output shape) |
| `bell-circuit.svg` | the same script, drawn by parsing the compiled `examples/bell.qasm` |
| `cli-help`, `cli-capabilities`, `cli-compile`, `cli-optimize`, `cli-semantic-error`, `cli-affine-error`, `cli-promise-error`, `cli-test` (`.svg`) | `script/docs/capture_cli.py`: real release-binary output with ANSI colours, converted to SVG and stamped with version, commit, platform and exit status |

The terminal images are **SVG renderings of captured output**, not raster screenshots, as agreed. Their stamp currently reads "commit 83b1185 + uncommitted changes". Re-run the script after committing to refresh it.

## 9. Remaining technical debt

* No source spans in the IR; parser spans count tokens rather than bytes.
* `qir/` naming and the unused IR vocabulary.
* Single `q`/`c` registers; user names are lost in the output.
* No function inlining, no feed-forward, no `qif`; `qfor` is just `for`.
* The ownership checker does not evaluate constant conditions (conservative "may have been measured"), and moves through computed indices are not tracked.
* The simulator has no seed and runs one shot.
* `error.rs::CompilerError` is unused; the `lazy_static` and `regex` dependencies are unused.
* `script/Build.sh` and `script/local.txt` are stale (hard-coded WSL path, version 0.4.1), and `dist/linux/qclang-linux-x86_64` is a committed binary of unknown provenance. Neither was changed.
* `release.yaml` uses the archived `actions-rs/toolchain`.

## 10. Recommended future direction

Keep QCLang's identity as a **type-safe front end with honest, verified lowering**:

* Evolve the internal IR into a span-carrying circuit IR with a DAG view.
* Treat OpenQASM 3 and QIR-Alliance QIR as export targets, and keep execution providers separate from compiler backends.
* Gate every optimization on randomized equivalence testing.
* The most valuable language additions are function inlining with ownership transfer, classical feed-forward, and borrowed qubit references.

See [ROADMAP.md](ROADMAP.md).

## 11. Exact first tasks to implement next

From [NEXT_STEPS.md](NEXT_STEPS.md), in dependency order:

1. Carry source spans into the IR (IM-1).
2. Prune unused IR operations and rename `qir/` (IM-3).
3. Named quantum/classical registers in OpenQASM output (ST-1).
4. Function inlining with ownership transfer and a recursion check (ST-2).
5. Gates `Sdg Tdg CZ CCX U` and a `PI` constant (ST-4).
6. Classical feed-forward with OpenQASM 2.0 `if (creg == n)` (ST-3).
7. A stable textual IR with IR-level golden tests (ST-5).
8. Commutation-aware gate cancellation on a circuit DAG (MT-1).
