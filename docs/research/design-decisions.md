# Design decisions

Recorded decisions, their rationale, and the alternatives that were considered. New decisions are appended.

## D1. Compile-time evaluation instead of IR-level classical control (2026-11)

**Decision.** The IR builder interprets all classical code in `main` and emits a straight-line circuit. Branches on measurement results are rejected unless they contain no quantum operations. (Since extended: see D10 for `if` on a measurement result.)

**Why.** OpenQASM 2.0 cannot express general classical control. The previous builder pretended to: it emitted both branches of every `if` and dropped loop bodies, which produced wrong circuits. Interpreting at compile time is simple and exact, and it gives the verifier and optimizer concrete qubits.

**Alternatives.** (a) An SSA IR with blocks and `Branch`/`Phi` (the unused `QirOp` variants), which would only pay off with a backend that can express it (OpenQASM 3, Adaptive QIR). (b) Partial evaluation with residual control flow. Both are deferred to the IR evolution work in the [roadmap](../development/ROADMAP.md).

**Consequence.** Programs must have compile-time-bounded loops (budget: 100,000 iterations).

## D2. Two-layer affine checking (2026-11)

**Decision.** An AST-level ownership checker reports source-located errors for statically resolvable paths. The IR verifier re-checks measurement linearity exactly on the unrolled circuit.

**Why.** Indices such as `q[i]` cannot be resolved on the AST without duplicating the evaluator. After unrolling they are concrete. The AST pass gives good messages for the common cases, and the IR pass guarantees soundness for the measurement rules.

**Moves through computed indices** (`let a: qubit = q[i];`, `f(q[i]);`) are checked in the builder. When a qubit gets another owner, its old place is marked as moved, so any later use through that place is an error.

## D3. Reject rather than approximate (2026-11)

**Decision.** Every construct the backend cannot lower faithfully produces an error that names the construct: `qif`, gates in a loop that a measurement controls, non-constant angles.

**Why.** A quantum compiler that silently emits a different circuit is worse than one that refuses. Users cannot easily inspect quantum output for correctness.

## D4. Optimizer contracts are explicit and tested by simulation (2026-11)

**Decision.** Each pass states what it preserves (full state vs. measured distribution) and is tested by randomized equivalence against a simulator that shares no code with the compiler.

**Alternative.** Formal verification (e.g. ZX-calculus equivalence checking, or a proof assistant). This is valuable for the planned commutation rules, but overkill for the two current passes.

## D5. Keep a project-specific IR; export standards (2026-11, recommendation)

See guiding decision 1 in [ROADMAP.md](../development/ROADMAP.md). In short: QIR-Alliance QIR and MLIR dialects are export or integration targets, not the core IR. The module should be renamed so that "QIR" stops meaning two different things.

## D6. No root Cargo workspace (2026-11)

**Decision.** `compiler/` and `runtime/` remain separate crates without a root workspace.

**Why.** `release.yaml` packages binaries from `compiler/target/...`. A root workspace would move `target/` and break releases. The workflow was updated in December 2026 and still relies on this path.

## D8. Hardware execution through a Python/Qiskit bridge (2026-11)

**Decision.** The `qiskit-sim`, `ibm-fake` and `ibm` providers call an embedded Python script that uses the official Qiskit SDKs, instead of calling IBM's REST API from Rust. The built-in Rust simulator (`local`) stays, so that nobody needs Python to run a program.

**Why.** IBM devices only accept circuits already transpiled to their native gates and qubit connectivity. Qiskit's preset pass managers do this with up-to-date device data. A Rust re-implementation would be large, would lag behind device changes, and would be hard to verify. The bridge also gives the noisy `ibm-fake` device models for free, and they exercise the exact hardware code path locally. Credentials stay with the Qiskit SDK.

**Costs.** A Python dependency for these providers (optional; the compiler and `local` provider need none). Errors cross a process boundary, which the JSON protocol handles. Qiskit-backed tests run only when `QCLANG_PYTHON` is set.

**Alternatives.** Pure-Rust REST for IBM (rejected: transpilation). IonQ's REST API, which accepts gate-level JSON and could be called from Rust (a candidate for a second provider). QIR submission via Azure Quantum (needs QIR export, roadmap LT-3).

## D7. One OpenQASM register for each variable (2026-12)

**Decision.** Each variable that creates qubits or bits becomes a register with its name, in the order of the program. This replaces a single `q` and a single `c`. There is no option for the old form.

**Why.** Functions bring their own helper qubits, and `q[17]` does not say what it is. The order keeps the number of every qubit and bit, so the counts do not change.

**Costs.** Python code that reads `result[0].data.c` breaks. `join_data()` works with both forms. The [RFC](../development/rfc-stdlib-and-modules.md#step-2-named-registers-st-1) has the rules and the measurements behind them.

## D9. OpenQASM 3 is the only output (2026-12)

**Decision.** The emitter targets OpenQASM 3 with `stdgates.inc`. OpenQASM 2.0 output was removed rather than kept as an option.

**Why.** OpenQASM 2.0 can only compare a whole classical register. OpenQASM 3 handles single bits and `else`, which measurement-dependent `if` needs. One output format also means one thing to test.

**Consequence.** Output is checked and executed through `qiskit-qasm3-import`, which rejects subroutines and integer variables. Functions therefore have to be inlined, and classical integer code stays evaluated at compile time (D1).

## D10. `if` on a measured bit holds its two branches (2026-12)

**Decision.** `QirOp::If` contains both branches as blocks of its own, and tests one classical bit. The builder lowers both branches from the same state and joins the variables afterwards.

**Why.** It maps one to one to OpenQASM 3, where control flow is nested, and the rest of the compiler keeps working on one ordered list. Joining after both branches makes the ownership rule exact, also for `q[i]`: consumed in either branch means gone.

**Alternatives.** Separate blocks with `Branch` and `Phi`, which would have to be turned back into nested `if`s for output. Conditions on several bits by copying branches, which hides how large the output gets; nested `if`s in the source say the same thing.
