# QCLang roadmap

## Stages

The project moves in stages, and each one has to pass its tests before the next begins.

| Stage | Goal | State |
|---|---|---|
| 1. Correct | Right results or a clear error: [16 feature tests against Qiskit, 6 unsafe programs](../../tests/stage1/README.md) | Done |
| 2. Promises | `given ... expect ...` stops [every broken textbook program](../../tests/stage2/README.md) | Done |
| 3. Bug contest | [20 real bugs in QCLang, Guppy and Q#](../../benchmarks/stage3/RESULTS.md) | Done. QCLang caught 19, the others 20, so its pass mark was not reached |
| 4. Playground | The compiler, the simulator and five lessons [in the browser](https://asmodeus14.github.io/qclang/playground/) | Done |
| 5. Release | `pip install qclang`, documentation and a new release | Done: [v0.3.0](https://github.com/Asmodeus14/qclang/releases/tag/v0.3.0) |

The rest of this page is the plan for the compiler. [implementation-status.md](implementation-status.md) describes where it stands. The plan is organised by time horizon. Each task has an ID, objective, technical explanation, dependencies, affected areas, acceptance criteria, complexity (S/M/L/XL) and testing requirements. The first concrete batch is [NEXT_STEPS.md](NEXT_STEPS.md). Two proposals look further ahead:

* [RFC: modules and a standard library](rfc-stdlib-and-modules.md): programs with several files, which work since version 0.5.0, and what comes into `std`.
* [RFC: QCLang 1.0 as a standalone language](rfc-standalone-v1-architecture.md): the milestones from 0.5 to 1.0, what the compiler checks and how, its internal layers, and where contributors can start.

## Guiding decisions

1. **Keep QCLang's own IR, and make it a proper circuit IR.** QCLang's value is in its front end (affine typing, compile-time classical evaluation). Its IR must preserve source spans and ownership facts, and nothing external does that for us. Adopting LLVM/QIR-Alliance QIR *as the internal IR* would mean a C++ toolchain dependency and an SSA/pointer model that hides the circuit structure our optimizer needs. MLIR quantum dialects (e.g. those used by CUDA-Q or Catalyst) are a better conceptual fit, but tie the project to the LLVM build. **Recommendation:** evolve `qir/` into an explicitly ordered, span-carrying circuit IR with a DAG view, and treat OpenQASM 3 and QIR-Alliance QIR as *export targets*. Rename the module to avoid confusion with QIR-Alliance QIR (e.g. `cir/`).
2. **Separate compiler backends from execution providers.** A backend turns IR into an artifact (OpenQASM 3, QIR). A provider submits an artifact somewhere (local simulator, Qiskit runtime, vendor cloud) and returns results. Compiling to QASM never implies execution.
3. **Only verifiable transformations.** Every optimization lands with randomized equivalence tests against an independent simulator, as the current passes do.
4. **Fail loudly.** New language features are either fully lowered or rejected. No partial support.

## Standards and projects referenced

| Project | Relevance |
|---|---|
| [OpenQASM 3](https://openqasm.com/) (3.1 released) | current and only target; `stdgates.inc` gate set. `if` on a measured bit is used. Not used yet: `while` on measurement results, classical types, subroutines, `switch` |
| [QIR Alliance spec](https://github.com/qir-alliance/qir-spec) (Base and Adaptive profiles, v1.0) | LLVM-based IR accepted by several hardware providers; Adaptive profile allows mid-circuit classical control |
| [Qiskit](https://github.com/Qiskit/qiskit) | `qasm3` import (`qiskit-qasm3-import`) used for validation and execution; transpiler as a reference for routing/basis translation |
| [Cirq](https://github.com/quantumlib/Cirq) | Moment-based circuit model; QASM import |
| [LLVM](https://llvm.org/) / [MLIR](https://mlir.llvm.org/) | QIR is LLVM IR; MLIR dialects inspire IR layering |

---

## Immediate priorities (stabilisation follow-ups)

### IM-1 Source spans through lowering (done)
* Delivered as `QirBlock::locs` and `QirFunction::qubit_names`; see [NEXT_STEPS.md](NEXT_STEPS.md#1-spans-in-the-ir-done).
* **Objective:** IR verifier and lowering errors point at `line:column`, as front-end errors do.
* **Technical:** add `span: Span` to `QirOp` (or a side table keyed by op index). Thread `Expr::span()` through `QirBuilder`, and fix synthetic spans in `parser.rs` (`position` counts tokens, not bytes).
* **Dependencies:** none. **Affected:** `ast.rs`, `parser.rs`, `qir/operations.rs`, `qir/builder.rs`, `qir/analysis.rs`.
* **Acceptance:** every `IR verification error` includes a source line. `affine.rs` IR-level tests assert line numbers.
* **Complexity:** M. **Tests:** update `tests/affine.rs`, `tests/ui`.

### IM-2 Observe CI on GitHub and fix the release workflow (done)
* Delivered in December 2026. CI runs on Linux and Windows. A pull request that changes `release.yaml` builds both archives without publishing. Still open: the Linux archive (not the Python wheel) must leave `ubuntu-22.04` before 23 March 2027 ([#9](https://github.com/Asmodeus14/qclang/issues/9)).
* **Objective:** green CI on Linux and Windows. The release workflow should use the maintained `dtolnay/rust-toolchain`.
* **Affected:** `.github/workflows/*.yml`.
* **Acceptance:** CI passes on a PR. A test tag builds both release archives.
* **Complexity:** S. **Tests:** CI itself.

### IM-3 Prune or implement unused IR vocabulary
* **Objective:** `QirOp` contains ~15 variants that nothing produces (`Load`, `Phi`, `Branch`, …). Remove them until IR-2 needs them, or gate them behind the new control-flow design.
* **Affected:** `qir/operations.rs`, `qir/mod.rs`.
* **Acceptance:** every `QirOp` variant is produced by the builder and handled by the verifier and every backend.
* **Complexity:** S. **Tests:** existing suites.

---

## Short-term development (language completeness on OpenQASM 3)

### ST-1 Named registers in output (done)
* **Objective:** preserve user names. `qreg q[3]` + `qubit anc` become `qubit[3] q; qubit[1] anc;`, and a `cbit` array `c` becomes `bit[n] c`. The [RFC](rfc-stdlib-and-modules.md#step-2-named-registers-st-1) has the rules for names, order and bits without a variable.
* **Technical:** the IR has the origin of every qubit and bit, and `codegen/registers.rs` makes registers from neighbours with the same origin. Names that are taken or reserved get a number.
* **Dependencies:** IM-1 (shares IR metadata changes). **Affected:** builder, `qir/mod.rs`, `codegen/`, goldens.
* **Acceptance:** all goldens show user names; Qiskit validation passes; `measure` targets the user's array; the counts stay the same. Python code that reads `data.c` breaks, so the documentation uses `join_data()` and the changelog says it.
* **Complexity:** M. **Tests:** `registers.rs`, golden regeneration, `validate_qasm.py`.

### ST-2 Function inlining with ownership transfer (done)
* **Objective:** calls to user functions compile. A function taking `qubit` consumes it, and returning `qubit` hands it back.
* **Technical:** inline at lowering time: evaluate arguments, bind parameters to the caller's values in a fresh scope, lower the body, and use the `return` value. Reject recursion (call-graph check). The ownership checker already treats arguments as moves; it must also treat the call result as a fresh owned value.
* **Dependencies:** IM-1 (spans for errors inside inlined bodies). **Affected:** `qir/builder.rs`, `semantics/ownership_checker.rs`, `semantics/analyzer.rs` (recursion detection).
* **Acceptance:** `tests/structs.qc` compiles (with its expect-error header removed); recursion gives a clear error; ownership tests cover pass-and-return.
* **Complexity:** M. **Tests:** lowering, affine, golden.

### ST-3 Classical feed-forward via OpenQASM 3 `if` (done)
* Delivered with a structured `If` op, which holds both branches, instead of a `ConditionalGate` op. The teleportation check is `teleport_sample_moves_any_state` in `compiler/tests/execution.rs`.
* **Objective:** support `if (r == 1) { X(q); }` where `r` is a measurement result.
* **Technical:** OpenQASM 3 conditions blocks on single bits: `if (c[0] == true) { ... } else { ... }`. Lower a branch on a measured `cbit` to such a block, and reject conditions that cannot be expressed with an error. Extend the verifier and the test simulator to model conditional gates.
* **Dependencies:** none. **Affected:** builder (runtime-region handling), IR (`ConditionalGate` op), verifier, emitter, simulator, `tests/common/statevector.rs`.
* **Acceptance:** a corrected `teleport.qc` (passing qubits by inlining, with Bob's corrections) compiles. Qiskit simulation of the output shows Bob's qubit equals the input state for |0⟩, |1⟩ and |+⟩ inputs.
* **Complexity:** L. **Tests:** lowering, golden, Qiskit-based teleportation check.

### ST-4 Gate set and constants (gates done, `PI` open)
* Delivered: `Sdg Tdg SX P CY CZ CH CP CRX CRY CRZ CCX CSWAP`, in every layer from the parser to the simulators. A function of the same name [replaces the gate](../language/quantum-operations.md#functions-with-the-name-of-a-gate), so programs that built these gates themselves keep working. Since 0.5.0 also [`U(θ,φ,λ,q)`](../language/quantum-operations.md#u-every-gate-on-one-qubit). Still open: `PI`.
* **Objective:** add `Sdg`, `Tdg`, `CZ`, `CCX` (Toffoli), controlled rotations, `U(θ,φ,λ)`, and a built-in `PI` constant.
* **Why:** eleven of the 20 programs in the [bug contest](../../benchmarks/stage3/RESULTS.md) had to build a Toffoli or a controlled rotation from `CNOT` and one-qubit gates.
* **Dependencies:** none. **Affected:** see the "New gate" row in [contributing.md](contributing.md).
* **Acceptance:** each gate has lowering, golden and equivalence coverage. Cancellation rules include `S·Sdg` and `CZ·CZ`.
* **Complexity:** S. **Tests:** as listed.

### ST-5 Stable textual IR with golden tests
* **Objective:** make `-f qir` a documented, parseable format, and use it for IR-level golden tests that are independent of the backend.
* **Dependencies:** IM-1, IM-3. **Complexity:** M.
* **Acceptance:** round-trip `print → parse → print` is the identity on all goldens.

---

## Medium-term development

### MT-1 Circuit DAG and commutation-aware optimization (Phase C/E)
* **Why:** adjacency-only cancellation misses most real opportunities (`H(a) H(b) H(a)`).
* **Technical:** build a dependency DAG over qubit wires; cancel inverse pairs that are adjacent *on every wire they touch*; merge consecutive rotations about the same axis (`RZ(a) RZ(b) → RZ(a+b)`, dropping `RZ(2πk)` only up to global phase, and documented as such); apply a small set of verified commutation rules (diagonal gates commute with CNOT controls, X with CNOT targets).
* **Dependencies:** ST-5 (IR goldens), ST-4. **Complexity:** L.
* **Risks:** global-phase subtleties; equivalence must be checked up to global phase for rotation merging. The test harness needs a phase-insensitive comparison.
* **Acceptance:** randomized equivalence (state, up to documented phase) on 1000+ circuits; measurable gate-count and depth reduction on a benchmark set committed to the repo.

### MT-2 Resource estimation (Phase C)
* **Objective:** report qubits, gate counts by type, T-count, CNOT count, depth and T-depth (`qclang compile -f json`).
* **Dependencies:** MT-1 (DAG). **Complexity:** S–M.
* **Acceptance:** numbers match Qiskit's `count_ops`/`depth` on all goldens.

### MT-3 OpenQASM 3 backend (Phase D) — **implemented (2026-12)**
* Delivered as the only backend: the emitter was switched to OpenQASM 3 and OpenQASM 2 was dropped. `if` on bits followed in ST-3.

Original plan:
* **Why:** OpenQASM 3 (current release 3.1) expresses mid-circuit measurement feedback, loops and subroutines natively, which are exactly the constructs QCLang currently rejects.
* **Technical:** a second emitter over the same IR. Start with the OpenQASM 2-equivalent subset plus `if` on bits (ST-3), then optionally emit `for` loops instead of unrolling.
* **Dependencies:** ST-1, ST-3. **Complexity:** M.
* **Risks:** the spec evolves; target 3.1 explicitly. Validate with `qiskit.qasm3` (`qiskit-qasm3-import`) or the reference `openqasm3` parser.
* **Acceptance:** all examples emit OpenQASM 3 that the reference parser accepts, with simulation equivalence to the OpenQASM 2 output.

### MT-4 Qiskit execution provider (Phase D, provider ≠ backend) — **implemented (2026-11)**
* Delivered as `--provider qiskit-sim | ibm-fake | ibm` with `qclang job`, `backends` and `providers`; see [ibm-quantum.md](../runtime/ibm-quantum.md). Remaining: a live-service integration test (needs an account in CI secrets), further vendors (IonQ, Braket), and moving providers into the `runtime` crate (needs a separate CLI crate).

Original plan:
* **Objective:** `qclang run --provider qiskit-aer --shots N` produces counts by calling an external Python environment. It is optional and off by default.
* **Technical:** a subprocess bridge passing QASM over stdin; no Python linked into the compiler. Clear errors if Python or Qiskit is missing.
* **Dependencies:** none. **Complexity:** M.
* **Risks:** environment fragility on Windows; must never be required by `cargo test`.
* **Acceptance:** documented; integration test gated on an environment variable.

### MT-5 Developer experience (Phase F)
* ~~Rich diagnostics with source excerpts and carets~~ **done** (`src/diagnostic.rs`)
* Syntax highlighting (a TextMate grammar for VS Code). **S**
* Multi-line REPL. **S**

---

## Long-term research directions

### LT-1 Richer quantum type system (Phase B)
* **Options studied:** (a) linear rather than affine qubits, requiring an explicit `discard`/`reset`, which catches forgotten qubits; (b) borrowed qubit references (`&qubit`) for gate-like functions that do not consume, in the style of Rust's borrow checker (Silq's *qfree*/*const* annotations are related prior work); (c) typed registers with lengths in the type (`qreg<N>`) and const generics.
* **Compatibility:** (b) fits the current path-based checker (borrows are "use" actions already). (a) is a small change to the end-of-scope check. (c) needs generics.
* **Decision:** (b) first, as `inout` parameters instead of references: `fn plus(inout q: qubit)`, called as `plus(q[0]);`. It makes reusable gate functions possible without moving qubits, and comes before the standard library. The [RFC](rfc-stdlib-and-modules.md#step-4-qubits-that-come-back-inout) has the rules.
* **Status:** (b) is **implemented (2026-12)** for `qubit` and `qreg[n]`; see [Affine ownership](../language/affine-ownership.md#10-inout-qubits-come-back). [quantum-semantics.md](../research/quantum-semantics.md#borrowing-for-one-call) says why it is sound across loops and branches. (a) and (c) are open.

### LT-2 Quantum functions and circuit abstractions
* User-defined gates (`gate bell(a, b) { ... }`) lowered to OpenQASM `gate` definitions; automatic `controlled(...)` and `adjoint(...)` for qfree bodies (compare Q# functors and Silq). **XL**
* Depends on LT-1, MT-1.

### LT-3 QIR-Alliance export (Phase D)
* Emit Base-profile QIR (LLVM IR text: `__quantum__qis__h__body`, …) from the circuit IR. Adaptive profile once ST-3 exists. Validate with an existing QIR tool (e.g. the PyQIR parser).
* Depends on ST-1, ST-3. **L**. Only worth doing when a target provider requires QIR.

### LT-4 Hardware-aware compilation (Phase E)
* Basis translation, qubit allocation and routing under a coupling map, with verification by simulation on small devices. This duplicates mature work in Qiskit's transpiler, so prefer delegating to the provider (MT-4) unless QCLang's ownership information enables something better (e.g. early qubit reuse after measurement).

### LT-5 Modules and packages (Phase F)
* **Done in 0.5.0:** [`import`](../language/modules.md) with one module for each file, `pub fn`, and [`std`](../language/standard-library.md) with its first two functions. Depends on ST-2. **L**.
* **Also done in 0.5.0:** [`qclang.toml`](../language/modules.md#projects-with-several-folders) with `name` and `version`. Its folder is the limit for imports.
* **Done since then:** [`qclang new`](../cli/commands.md#new), and [`qclang build`](../cli/commands.md#build) with `main` in `qclang.toml`.
* **Open:** the rest of the library, and `[dependencies]` in `qclang.toml` with the command `fetch`.
* **Decided:** other files can only call functions with `pub`, and the manifest `qclang.toml` comes last. Single files, imports and `std` work without one.
* The [RFC](rfc-stdlib-and-modules.md#step-3-modules) has the syntax, the rules for names and the errors. The [plan for 1.0](rfc-standalone-v1-architecture.md#m2-projects-and-modules-v05) has the order and the manifest.

### LT-6 Language Server Protocol
* Diagnostics and hover through `tower-lsp`, reusing the front end. Depends on IM-1 and MT-5. **M**.

---

## Phase map

| Phase (from the original brief) | Tasks |
|---|---|
| A: correctness and stability | IM-1, IM-2, IM-3, ST-5 |
| B: advanced language | ST-2, ST-4, LT-1, LT-2, LT-5 |
| C: IR evolution | IM-3, ST-5, MT-1, MT-2 |
| D: backend ecosystem | ST-3, MT-3, MT-4, LT-3 |
| E: advanced optimization | MT-1, LT-4 |
| F: developer experience | MT-5, LT-6 |
