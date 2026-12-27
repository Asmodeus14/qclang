# Next steps: the first implementation batch

These eight tasks for the compiler follow the stabilisation pass of November 2026, in dependency order. Three are done, and most of task 5. They wait until Stage 5, the first proper release, is finished; see [ROADMAP.md](ROADMAP.md#stages). Each is small enough to review in one PR. IDs refer to [ROADMAP.md](ROADMAP.md).

| # | Task | Roadmap | Depends on | Size |
|---|---|---|---|---|
| 1 | ~~Carry source spans into the IR~~ **done** | IM-1 | — | M |
| 2 | Prune unused IR operations; rename `qir/` to avoid confusion with QIR-Alliance QIR | IM-3 | — | S |
| 3 | Named quantum and classical registers in OpenQASM output | ST-1 | 1 | M |
| 4 | ~~Function inlining with ownership transfer and a recursion check~~ **done** | ST-2 | 1 | M |
| 5 | ~~Gates `Sdg Tdg CZ CCX` and controlled rotations~~ **done**; `U` and a `PI` constant are open | ST-4 | — | S |
| 6 | ~~Classical feed-forward with OpenQASM 3 `if`~~ **done** | ST-3 | 4 | L |
| 7 | Stable textual IR and IR-level golden tests | ST-5 | 1, 2 | M |
| 8 | Commutation-aware gate cancellation on a circuit DAG | MT-1 | 5, 7 | L |

## 1. Spans in the IR (done)

Implemented as `QirBlock::locs` (one `Option<SourceLoc>` per op, kept in sync by `add_op_at`/`retain_ops`/`remove_ops`) and `QirFunction::qubit_names`. The verifier and the builder point at the exact expression. Parser `Span::start/end` still count tokens; `src/diagnostic.rs` turns them into text ranges.

Original plan:
* Add an optional span to every `QirOp` (a parallel `Vec<Span>` in `QirBlock` keeps the op enum small).
* Make parser spans real byte ranges: today `Span::start/end` count tokens.
* **Done when:** `qclang compile` on `compiler/tests/ui/fail/unrolled_double_measure.qc` prints `line 5` in the IR verification error, and `tests/affine.rs` asserts it.

## 2. IR cleanup
* Remove `QirOp` variants that nothing produces (`ClassicalAssign`, `BinaryOp`, `UnaryOp`, `Load`, `Store`, `GetElementPtr`, struct/array ops, `Phi`, `Branch`, `Jump`; not `If`) and unused `QirType`/`BitState` members, or move them behind a documented design for IR-level control flow.
* Rename `qir` → `cir` (circuit IR), keeping a deprecated re-export for one release.
* **Done when:** every remaining variant is produced and handled; the docs no longer need a naming caveat.

## 3. Named registers
* `qreg data[3]` → `qubit[3] data;`; each loose `qubit x` → `qubit x;`; `cbit` arrays → `bit[n] name;`; scalar `cbit`s → `bit name;`.
* Sanitise names against OpenQASM keywords.
* **Done when:** goldens are regenerated and reviewed, and `script/validate_qasm.py` passes.

## 4. Inlining (done)
* `inline_call` in `qir/builder.rs` lowers the function's body at each call. `SemanticAnalyzer::check_recursion` rejects recursion. See [Functions](../language/classical-control-flow.md#functions).

## 5. Gate set (partly done)
* Done: `Sdg Tdg SX P CY CZ CH CP CRX CRY CRZ CCX CSWAP`. Open: `U(θ, φ, λ)` and `PI`.
* Follow the "New gate" checklist in [contributing.md](contributing.md) for each gate.
* `PI` is a predefined immutable `float`.
* **Done when:** each gate has golden, lowering and equivalence coverage, and cancellation includes `S·Sdg`, `T·Tdg` and `CZ·CZ`.

## 6. Feed-forward (done)
* `lower_measured_if` in `qir/builder.rs` lowers an `if` on one measured bit to `QirOp::If`, which holds both branches. See [Conditions that depend on measurements](../language/classical-control-flow.md#conditions-that-depend-on-measurements).
* Still open: conditions on several bits without nesting, and loops that a measurement controls.

## 7. Textual IR
* Document the grammar, write a parser, and add `tests/ir_golden/`.
* **Done when:** `print(parse(print(ir))) == print(ir)` holds for every golden.

## 8. Commutation-aware cancellation
* Build a per-wire DAG and cancel inverse pairs that are adjacent on all their wires. Add a minimal, documented commutation table.
* **Done when:** the randomized equivalence suite (extended to 1000 circuits) passes, and `H(a) H(b) H(a) → H(b)` is in the goldens.

**Not in this batch:** QIR-Alliance export, providers, and a richer type system. Those come after tasks 1–8, as the roadmap describes.
