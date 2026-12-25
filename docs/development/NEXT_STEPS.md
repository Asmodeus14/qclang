# Next steps: the first implementation batch

These eight tasks follow the stabilisation pass, in dependency order. Each is small enough to review in one PR. IDs refer to [ROADMAP.md](ROADMAP.md).

| # | Task | Roadmap | Depends on | Size |
|---|---|---|---|---|
| 1 | ~~Carry source spans into the IR~~ **done** | IM-1 | — | M |
| 2 | Prune unused IR operations; rename `qir/` to avoid confusion with QIR-Alliance QIR | IM-3 | — | S |
| 3 | Named quantum and classical registers in OpenQASM output | ST-1 | 1 | M |
| 4 | Function inlining with ownership transfer and a recursion check | ST-2 | 1 | M |
| 5 | Gates `Sdg Tdg CZ CCX U` and a `PI` constant | ST-4 | — | S |
| 6 | Classical feed-forward with OpenQASM 3 `if` | ST-3 | 3, 4 | L |
| 7 | Stable textual IR and IR-level golden tests | ST-5 | 1, 2 | M |
| 8 | Commutation-aware gate cancellation on a circuit DAG | MT-1 | 5, 7 | L |

## 1. Spans in the IR (done)

Implemented as `QirBlock::locs` (one `Option<SourceLoc>` per op, kept in sync by `add_op_at`/`retain_ops`/`remove_ops`) and `QirFunction::qubit_names`. The verifier now reports, for example, `IR verification error at line 5:19: Qubit q[1] (q1) is measured more than once (first measured at line 4:42)`. Still open: parser `Span::start/end` count tokens rather than bytes, and lowering errors report only the line.

Original plan:
* Add an optional span to every `QirOp` (a parallel `Vec<Span>` in `QirBlock` keeps the op enum small).
* Make parser spans real byte ranges: today `Span::start/end` count tokens.
* **Done when:** `qclang compile` on `compiler/tests/ui/fail/unrolled_double_measure.qc` prints `line 5` in the IR verification error, and `tests/affine.rs` asserts it.

## 2. IR cleanup
* Remove `QirOp` variants that nothing produces (`ClassicalAssign`, `BinaryOp`, `UnaryOp`, `Load`, `Store`, `GetElementPtr`, struct/array ops, `Phi`, `Branch`, `Jump`) and unused `QirType`/`BitState` members, or move them behind a documented design for IR-level control flow.
* Rename `qir` → `cir` (circuit IR), keeping a deprecated re-export for one release.
* **Done when:** every remaining variant is produced and handled; the docs no longer need a naming caveat.

## 3. Named registers
* `qreg data[3]` → `qubit[3] data;`; each loose `qubit x` → `qubit x;`; `cbit` arrays → `bit[n] name;`; scalar `cbit`s → `bit name;`.
* Sanitise names against OpenQASM keywords.
* **Done when:** goldens are regenerated and reviewed, and `script/validate_qasm.py` passes.

## 4. Inlining
* Lower `Expr::Call` by evaluating arguments, binding parameters, lowering the callee body in a fresh scope, and returning its `return` value.
* Detect recursion in `SemanticAnalyzer` (call graph); reject it with a clear message.
* Ownership: the call result is a fresh owned value; quantum arguments are moved (already true).
* **Done when:** `tests/structs.qc` compiles without its `expect-error` header, and new lowering and affine tests cover pass-and-return.

## 5. Gate set
* Follow the "New gate" checklist in [contributing.md](contributing.md) for each gate.
* `PI` is a predefined immutable `float`.
* **Done when:** each gate has golden, lowering and equivalence coverage, and cancellation includes `S·Sdg`, `T·Tdg` and `CZ·CZ`.

## 6. Feed-forward
* Limited to: condition `cbit == 0|1` (or `!=`); a body made only of gate applications; an optional else.
* Emit `if (c[0] == true) { x q[2]; }`, with an `else` block where needed. `qiskit-qasm3-import` compares a bit only with `true` or `false`, not `1` or `0`.
* Extend the verifier, the built-in simulator and the test statevector simulator with conditional gates (branching over measurement outcomes).
* **Done when:** a teleportation example (rewritten to keep ownership in `main` or to use inlining) compiles. A Qiskit simulation over |0⟩, |1⟩ and |+⟩ inputs confirms that Bob's qubit matches.

## 7. Textual IR
* Document the grammar, write a parser, and add `tests/ir_golden/`.
* **Done when:** `print(parse(print(ir))) == print(ir)` holds for every golden.

## 8. Commutation-aware cancellation
* Build a per-wire DAG and cancel inverse pairs that are adjacent on all their wires. Add a minimal, documented commutation table.
* **Done when:** the randomized equivalence suite (extended to 1000 circuits) passes, and `H(a) H(b) H(a) → H(b)` is in the goldens.

**Not in this batch:** QIR-Alliance export, providers, and a richer type system. Those come after tasks 1–8, as the roadmap describes.
