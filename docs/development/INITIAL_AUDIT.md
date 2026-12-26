# QCLang — Initial Engineering Audit

> **Historical document.** This is the audit of 12 November 2026 and is not updated. Test counts, OpenQASM 2.0 output and open problems have changed since. For today, see the [implementation status](implementation-status.md), the [roadmap](ROADMAP.md) and the [changelog](../../CHANGELOG.md).

| | |
|---|---|
| Audit date | 2026-11-12 |
| Audited commit | `83b1185` (`master`, "Added Optimization -Dead and cancel gates : Simulators") |
| Working tree at start | clean (`git status` reported no changes) |
| Toolchain | `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`, Windows 11 x86_64 (MSVC) |
| Method | Full read of every source file, plus a baseline build/test/lint run and probe programs compiled with the **unmodified** release binary |

Everything in this document describes the repository **before** any change made during
the stabilization pass. For what changed, see [FINAL_REPORT.md](FINAL_REPORT.md).

---

## 1. Actual architecture

```
qclang/
├── compiler/                 Rust crate `qclang_compiler` v0.2.2 (no Cargo workspace at the root)
│   ├── build.rs              embeds `git rev-parse --short HEAD` as GIT_HASH
│   └── src/
│       ├── lib.rs            Compiler::compile_with_stats — the real pipeline
│       ├── lexer.rs          logos-based tokenizer
│       ├── parser.rs         hand-written recursive-descent parser → ast.rs
│       ├── ast.rs
│       ├── semantics/        SemanticAnalyzer (types/scopes), OwnershipChecker (UNUSED), symbols, errors
│       ├── qir/              "QIR": QCLang's own internal IR (types, ops, builder, optimizer, analysis)
│       ├── codegen/qasm.rs   QIR → OpenQASM 2.0 text
│       ├── simulator.rs      toy statevector simulator over QIR (used by `qclang run --simulate`)
│       ├── error.rs          CompilerError enum (unused)
│       ├── ir.rs             legacy IR (only compiled into the `qclang-test` demo binary)
│       ├── main.rs           `qclang-test` demo binary (re-declares all modules; prints "PHASE 1.5 COMPLETE")
│       └── bin/qclang.rs     the `qclang` CLI (clap)
├── runtime/                  crate `qclang-runtime` — empty `lib.rs`; manifest does not resolve
├── tests/*.qc, *.qasm        example programs + checked-in outputs (not wired into `cargo test`)
├── dist/linux/…              a committed prebuilt Linux binary
├── script/Build.sh, local.txt  developer notes / a WSL-path-specific build script
└── .github/workflows/release.yaml   tag-triggered release build (Linux + Windows); no CI for tests
```

The pipeline that actually runs (`lib.rs::compile_with_stats`):

```
source → lexer::tokenize → Parser::parse_program → SemanticAnalyzer::analyze_program
       → QirBuilder::build_from_program → [QirOptimizer if -O] → QirAnalyzer::analyze_module
       → QASMGenerator::generate → OpenQASM 2.0 text + CompileStats
```

Important observations about this pipeline:

* `OwnershipChecker` — the module that was meant to enforce affine rules — is **never
  invoked** anywhere. No affine checking happens at all.
* "QIR" in this codebase is a **project-internal** IR. It is unrelated to the
  QIR Alliance / Microsoft LLVM-based Quantum Intermediate Representation.
* The QIR builder lowers **every** function into one module, and the QASM generator
  concatenates all functions into one circuit.
* The QIR analyzer runs only *after* optimization, and its "linearity" check is a stub
  that only counts qubits.

## 2. Implemented functionality (verified working at baseline)

* Lexing of the documented token set (keywords, int/float/string literals, `|01>` ket literals, operators, comments).
* Parsing of functions, `let`/`let mut`, C-style declarations (`qubit q = |0>;`), `qreg`, arrays,
  `type` aliases, `struct` definitions and literals, tuples, `if`/`else`, `while`, `for … in range(a, b[, s])`,
  `qif`/`qelse`/`qfor`, `break`/`continue`/`return`, operator precedence (`|` < `&` < `==` < `<` < `+` < `*` < unary).
* Type checking of literals, arithmetic, comparisons, struct fields, tuple indexing, qreg indexing, immutable-variable assignment, reassignment of a quantum variable via `q = …`.
* Lowering of **straight-line** code in a single function: qubit/qreg allocation (including `|1>` init via `x`), H/X/Y/Z/S/T/CNOT/SWAP on directly named qubits or constant/loop-variable-indexed register elements, measurement into fresh classical bits.
* `for … in range(a, b)` loops with compile-time-constant bounds are unrolled.
* Optional `-O`: adjacent identical self-inverse gate cancellation; removal of gates on qubits never connected to a measurement.
* Bell-state programs (`tests/bell_state.qc`, `tests/test_sim.qc`) compile to correct OpenQASM 2.0.
* `qclang run --simulate` simulates H/X/CNOT/measure on `main`.

## 3. Incomplete functionality

| Feature | State at baseline |
|---|---|
| Affine ownership (no-cloning, use-after-measure) | Not enforced (checker never called) |
| Classical `if`/`else` | Both branches are emitted unconditionally |
| `while` | Body emitted exactly once, condition ignored |
| `qif` / `qelse` / `qfor` | Parsed; **body silently dropped** by the builder |
| `range(a, b, step)` | Step parsed but ignored |
| Assignments (`x = …`, `x += …`) | Ignored by the builder |
| Parametric rotations RX/RY/RZ | **Angle is always emitted as `0`** |
| User function calls | Lowered to `Null`; callee effects never appear in `main` |
| Structs/tuples holding qubits | Operations through them silently dropped |
| Gate on a whole `qreg` (`H(q)`) | Silently dropped |
| `break` / `continue` | No-ops |
| Return-type checking | Not implemented (emits a warning for every non-unit function) |
| Tuple destructuring `let (a, b): T = e;` | Parsed and then **discarded** (bindings vanish) |
| `-f json`, `-f qir`, `-f both` | All write plain QASM |
| `qclang test` | Hard-coded table that always prints PASS (including "shors_algorithm") |
| Constant folding, CSE | Empty functions, though listed as capabilities |
| Runtime crate | Empty; does not build |

## 4. Known bugs (each reproduced with the baseline release binary)

Every program below was compiled with `qclang compile <file>` (no `-O` unless stated). Every run exited with code **0**.

| # | Probe | Baseline output | Severity |
|---|---|---|---|
| B1 | `RX(1.5, q);` | `rx(0) q[0];` | **Miscompile** |
| B2 | `let x: int = 1; if (x == 2) { X(q); } else { Z(q); }` | `x q[0]; z q[0];` (both branches) | **Miscompile** |
| B3 | `qfor i in range(0,2) { H(q[i]); }` | no `h` emitted | **Miscompile** |
| B4 | `qreg q[2]; H(q);` | no `h` emitted | **Miscompile** |
| B5 | `for i in range(0, 4, 2) { X(q[i]); }` | `x` on q[0..3] (step ignored) | **Miscompile** |
| B6 | `tests/registers.qc` (`if ((i/2)*2 == i) X(q[i])`) | `x` on all 4 qubits | **Miscompile** |
| B7 | `tests/teleport.qc` | teleport protocol absent from output | **Miscompile** |
| B8 | two functions `helper` + `main` | both emitted into the same qubits/cbits (`measure q[0] -> c[0]` twice) | **Miscompile** |
| B9 | `measure(q); H(q); measure(q);` (use after measurement) | accepted | Type-safety hole |
| B10 | `let b: qubit = a; H(a); H(b);` (cloning) | accepted | Type-safety hole |
| B11 | `CNOT(a, a);` | `cx q[0], q[0];` — invalid in OpenQASM 2.0 | Invalid output |
| B12 | `H(a) @;` (illegal character) | lexer prints an error to stderr, compilation **succeeds** | Error swallowed |
| B13 | `let b: bool = true;` | "Variable 'true' not found" (`true`/`false` are not tokens) | Language bug |
| B14 | calling a function defined later in the file | "Function 'later' used before definition" | Language bug |
| B15 | `H(5);` | accepted, emits nothing | Type-safety hole |
| B16 | `-O` on a program with no measurement (`H(a); X(a);`) | all gates deleted | Optimizer over-reach |
| B17 | `-O` on `H X X H` | `X X` cancelled, `H H` left behind | Missed optimization (not unsafe) |
| B18 | any compile/check/run failure | process exits with **0** (CLI.md documents 1) | CLI bug |
| B19 | `qclang test` | prints PASS for five algorithms that are never run | Fabricated output |
| B20 | `qclang info` | "License: Apache-2.0 / MIT" (the project is Apache-2.0 only); "x86_64" hard-coded | Incorrect output |
| B21 | `qclang benchmark` | benchmarks a program (`q = H(q)`) that fails semantic analysis | Meaningless numbers |
| B22 | every compilation | library prints "Function 'main' has non-unit return type but return statement checking not implemented" to stderr | Noise |
| B23 | `tests/structs.qc` | `measure(node.q)` silently dropped | **Miscompile** |
| B24 | empty program | `qreg q[1]; creg c[1];` declared anyway | Cosmetic |

Other defects found by reading the code (confirmed later by regression tests):

* Lexer: line numbers for tokens at the start of a line are off by one (`source[..pos].lines()` drops the trailing empty line), and line lookup is O(n²). Integer literals that overflow `i64` are dropped silently. Two consecutive tuple indices (`t.0.1`) lex as a float.
* Parser: `recover_to_next_function` consumes the `fn` of the *next* function, hiding it; struct-literal ambiguity for `if x { … }`; errors at end-of-file are reported at line 0.
* Semantics: `if`/`while` conditions are never type-checked; call arguments are never type-checked; `c[0] = …` and `q[0] = …` bypass the mutability and affine checks; `cbit c;` fails ("Int vs Cbit"); `m == 1` with `m: cbit` is a type error, which rejects the repository's own examples' intended style; duplicate `let` reports two errors.
* Simulator: ignores `|1>` initialization; supports only H, X, CNOT.
* `compile -f json|qir|both` all write QASM; `run` labels gate count as "Depth".
* Version strings disagree: `0.2.2` (Cargo.toml), `0.6.0` (`lib.rs` `VERSION`, CLI banner, SYNTAX.md), `0.1.4` (README badge), `0.4.1` (`script/Build.sh`).

## 5. Missing tests

At baseline, `cargo test` ran **0 tests** in 4 test harnesses. There were no unit tests, no integration tests,
no golden tests, and no CLI tests. `tests/*.qc` + `tests/*.qasm` are not connected to any harness, and
several of the checked-in `.qasm` files do not match what the compiler produces
(e.g. the committed `tests/bell_state.qasm` lacks the measurements the compiler emits).

## 6. Technical debt

* Dead code: `OwnershipChecker`, `error.rs::CompilerError`, legacy `ir.rs`, the `qclang-test` binary (`main.rs` re-declares every module and contains sample programs that use syntax the parser rejects), many unused `QirOp` variants (`Load`, `Store`, `Phi`, …), unused maps in `QASMGenerator`.
* The library prints to stderr (`eprintln!` in `lib.rs` and `lexer.rs`).
* Spans are mostly synthetic (`position` counts tokens, not bytes); QIR carries no source location.
* `QirFunction` stores blocks in a `HashMap`, so iteration order is unspecified; the builder only ever creates one block, which hides this.
* Code is not `rustfmt`-formatted (1,290 diff hunks).
* `.gitignore` contains `/compiler/target/*rs`, which does not ignore build output.
* `build.rs` watches `.git/HEAD` relative to `compiler/`, which doesn't exist.
* A prebuilt binary is committed under `dist/`.

## 7. Documentation inaccuracies

| Document | Claim | Reality at baseline |
|---|---|---|
| README | "Prevents use-after-measurement" | Not enforced (B9) |
| README | `cargo install --path .` | Fails — no `Cargo.toml` at the repo root |
| README | badge version 0.1.4; links `syntax.md` | Crate is 0.2.2; file is `SYNTAX.md` |
| README | "QIR & Optimizing Backend … (QIR phase in progress)" | Ambiguous: the IR is internal, not QIR-Alliance QIR |
| CHANGELOG 0.1.4 | "Using a qubit after `measure()` is now correctly blocked" | Not blocked |
| CHANGELOG 0.1.4 | "constant folding" optimization | Empty stub |
| CHANGELOG 0.1.4 | "`qfor` and `qif` constructs" | Parsed only; bodies dropped |
| CHANGELOG | `[0.3.0] - Previous Release` listed *below* 0.1.4 | Version ordering inconsistent |
| SYNTAX.md | "v0.6.0" | Crate is 0.2.2 |
| SYNTAX.md §2.2 | `let pair: (int, qubit) = (1, |0>)` + `pair.0` | Parses, but any quantum use of `pair.1` is dropped |
| SYNTAX.md §5 | `fn prepare_qubit(...) -> qubit { ... return q; }` usable | Callee never lowered into the caller |
| SYNTAX.md §6.3 | `RX(3.14, q0)` | Emitted as `rx(0)` |
| SYNTAX.md §7 | "No Cloning … the original `q1` is consumed" | Not enforced (B10) |
| CLI.md | `-f json` "Metadata JSON", `-f qir` | Both write QASM |
| CLI.md | `test` "Runs the internal compiler verification suite" | Hard-coded PASS table (B19) |
| CLI.md | `capabilities` lists "hardware backends" | No hardware backends exist |
| CLI.md | Exit code 1 on compilation error | Exit code 0 (B18) |
| `capabilities` output | "Execution of QIR modules", "QIR analysis and verification", "Type-safe intermediate representation" | Overstated; see §1 |
| CONTRIBUTING | "create your branch from `main`", `cargo build` at root | Default branch is `master`; there is no root manifest |

## 8. Build and release status (baseline commands, run in `compiler/`)

| Command | Result |
|---|---|
| `cargo build --all-targets` | **Success**, 84 warnings (28 in the library) |
| `cargo test` | Success — **0 tests** ran |
| `cargo fmt --check` | **Fail** — 1,290 diff hunks |
| `cargo clippy --all-targets --all-features -- -D warnings` | **Fail** — first error in `build.rs` (`needless_borrows_for_generic_args`); compilation stops there |
| `cargo build --release` | Success (2 warnings) |
| `cargo build` in `runtime/` | **Fail** — `no matching package named 'qclang-compiler' found` (package is `qclang_compiler`) |
| CI | Only `release.yaml` (on `v*` tags). It uses the archived `actions-rs/toolchain@v1`. No test/lint CI. |

## 9. Recommended priorities

1. **Stop silent miscompilation.** Every construct the backend cannot lower faithfully must be a compile error; the cheap cases (constant angles, constant `if`, loop step, register broadcast) should be lowered correctly.
2. **Enforce the advertised affine rules** (wire in the ownership checker; add a QIR-level linearity verifier on concrete qubit IDs).
3. **Make the CLI truthful** — non-zero exit on failure, real `test` command, real output formats, correct metadata.
4. **Build a test suite** with golden QASM, invalid-program tests, CLI tests and statevector-based optimizer equivalence tests.
5. **Make the optimizer contract explicit** and safe for measurement-free circuits.
6. **Rewrite the documentation** to match verified behaviour, with diagrams and real captured output.
7. **Then** plan language growth (function inlining, classical feed-forward, OpenQASM 3) on top of a span-carrying, verified IR.
