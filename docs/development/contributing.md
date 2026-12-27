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
| New gate | `ast.rs::Gate`, `lexer.rs::is_gate_name`, `parser.rs::parse_gate_application`, `semantics/analyzer.rs::gate_name`, `qir/operations.rs`, `codegen/qasm.rs`, `simulator.rs`, `statevector.rs`, `tests/common/statevector.rs` | lowering + golden + optimizer equivalence |
| New optimization | `qir/optimizer.rs` | pass tests + randomized equivalence in `tests/optimizer.rs` |
| CLI change | `bin/qclang.rs` | `tests/cli.rs`; regenerate captures |
| New documentation page | `docs/`, and the menu in `website/astro.config.mjs` | the [site tests](testing.md#documentation-site-tests) |

## Regenerating documentation images

```bash
cd compiler && cargo build --release && cd ..
python script/docs/gen_diagrams.py     # pipeline, IR lowering, Bell circuit
python script/docs/capture_cli.py     # terminal captures
```

`gen_diagrams.py` asserts that the compiler output still has the expected shape. If it fails, update the diagram code, not the assertion alone. Each capture is stamped with the version, commit and platform. Recapture after committing so the stamp no longer says "uncommitted changes".

## Branches and commits

* Branch from `master`.
* Commit messages in the imperative mood, first line ≤ 72 characters.
* Keep formatting-only changes in separate commits from logic changes.
