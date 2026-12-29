# Contributor guide

The short version is in [CONTRIBUTING.md](../../CONTRIBUTING.md). This page explains *how* to work on each part of the compiler.

## Principles

1. **Correct output or a clear error.** If a construct cannot be lowered faithfully, reject it with a message that names the construct. Never drop it.
2. **Never weaken type or ownership checks** to make a program compile.
3. **Documentation follows code.** A behaviour change updates the relevant page in `docs/` and the [implementation status](implementation-status.md).
4. **No unnecessary dependencies.** Rust tests use only the standard library plus crates the compiler already depends on. Only `tests/stage1/` needs Python and Qiskit.

## Where to make a change

| Change | Files | Tests to add |
|---|---|---|
| New token / keyword | `lexer.rs`, `parser.rs::token_to_string`, and the colours in `playground/src/language.ts` and `website/src/grammars/qc.json` | `tests/lexer.rs` |
| New syntax | `parser.rs`, `ast.rs` | `tests/parser.rs` |
| New type rule | `semantics/analyzer.rs` | `tests/semantics.rs` + `tests/ui/fail/*.qc` |
| New ownership rule | `semantics/ownership_checker.rs` (and `qir/analysis.rs` if it needs concrete qubits) | `tests/affine.rs` |
| New function in `std` | `std/<module>.qc`, for a new module also `modules.rs::STD`, and `docs/language/standard-library.md`. The [rules](rfc-stdlib-and-modules.md#rules-for-every-function) say what it needs | `tests/std_library.rs` checks every function; a call in `tests/golden/std_library.qc` |
| New gate | `ast.rs::Gate`, `lexer.rs::is_gate_name`, `parser.rs::parse_gate_application`, `semantics/analyzer.rs::gate_name` and `GATES`, `qir/operations.rs`, `codegen/qasm.rs`, `simulator.rs`, `statevector.rs`, `lib.rs::capabilities`, `tests/common/statevector.rs`, and the colours in `playground/src/language.ts` and `website/src/grammars/` | its matrix in `tests/gates.rs::matrices`; `tests/execution.rs`; golden (`all_gates.qc`); the random circuits in `tests/optimizer.rs` |
| New optimization | `qir/optimizer.rs` | pass tests + randomized equivalence in `tests/optimizer.rs` |
| CLI change | `bin/qclang.rs` | `tests/cli.rs`; regenerate captures |
| New documentation page | `docs/`, and the menu in `website/astro.config.mjs` | the [site tests](testing.md#website-tests) |

## Regenerating documentation images

The logo (`qclang-mark-light.svg`, `qclang-mark-dark.svg` and `favicon.svg`) is drawn by hand. All other images in [`docs/assets/`](../assets) are generated from the real compiler by [`gen_diagrams.py`](../../script/docs/gen_diagrams.py) (diagrams) and [`capture_cli.py`](../../script/docs/capture_cli.py) (terminal captures):

```bash
cd compiler && cargo build --release && cd ..
python script/docs/gen_diagrams.py     # pipeline, IR lowering, Bell circuit
python script/docs/capture_cli.py     # terminal captures
```

`gen_diagrams.py` asserts that the compiler output still has the expected shape. If it fails, update the diagram code, not the assertion alone. Each capture is stamped with the version, commit and platform. Recapture after committing so the stamp no longer says "uncommitted changes".

## Issues, commits and pull requests

[CONTRIBUTING.md](../../CONTRIBUTING.md#pull-requests) has the rules. In short:

* Issues are not reserved or assigned in advance. Open a pull request when your fix is ready.
* Some AI assistance is fine if you understand the code. The pull request says what changed, why, and how you tested it.
* Keep formatting-only changes in separate commits from logic changes.
