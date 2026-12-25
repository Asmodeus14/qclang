# Contributing to QCLang

Thank you for considering a contribution! QCLang aims to be a *technically credible* quantum language, so correctness and honest documentation matter more than feature count.

## Reporting bugs

- Use a clear, descriptive title.
- Include the smallest `.qc` program that shows the problem, the exact `qclang` command, the output you got, and what you expected.
- Say which version you used (`qclang --version`) and your OS.

A **silent miscompilation**, where a program is accepted and produces a circuit that does not do what the source says, is the most serious class of bug. Please label it as such.

## Development setup

The compiler crate lives in `compiler/`; there is no workspace at the repository root.

```bash
git clone https://github.com/Asmodeus14/qclang.git
cd qclang/compiler
cargo build
cargo test
```

## Before opening a pull request

Branch from `master` and run the same checks as CI:

```bash
cd compiler
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

- Every bug fix needs a regression test. Every language feature needs both a valid and an invalid example (see [docs/development/testing.md](docs/development/testing.md)).
- If you change generated QASM intentionally, regenerate goldens with `UPDATE_GOLDEN=1 cargo test --test golden` and review the diff.
- Never weaken a type or ownership check to make a program compile.
- Update the documentation and [implementation status](docs/development/implementation-status.md) when behaviour changes.

More detail on workflow and conventions: [docs/development/contributing.md](docs/development/contributing.md).

## Style

- Git commit messages: present tense, imperative mood ("Add feature"), first line ≤ 72 characters.
- Rust: standard `rustfmt`; no `#[allow(...)]` to silence clippy without a justification in a comment.

---

## 🧩 The Quantum Challenge

We believe that great contributors have an eye for hidden patterns. Deep within the codebase—or perhaps staring you right in the face—is a superposition of data waiting to be observed.

If you can collapse the wave function of the text below, create a file named `solution.txt` in your PR containing the deciphered phrase.

**The Entangled String:**
`ZGV2ZWloY2FfeWNhbXJlcHVzX211dG5hdXE=`

> *Hint: Sometimes you have to look back to move forward, and translate the base of your reality.*
