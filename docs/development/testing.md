# Testing

The Rust tests live in `compiler/tests/`, plus unit tests in some source files. All of them run with:

```bash
cd compiler
cargo test
```

## Suites

| File | What it covers | Tests |
|---|---|---|
| `lexer.rs` | tokens, positions (incl. CRLF, non-ASCII columns), lexical errors | 16 |
| `parser.rs` | precedence, associativity, declarations, control flow, recovery, EOF, limits | 19 |
| `semantics.rs` | types, scopes, mutability, calls, recursion, returns, gates, measure | 34 |
| `affine.rs` | every ownership rule, valid and invalid; IR-verifier cases | 31 |
| `inout.rs` | `inout` parameters: qubits that do not survive, qubits passed twice, the digits of promises, random nested calls against the same gates without calls (150 programs) | 25 |
| `lowering.rs` | compile-time evaluation, unrolling, function calls, `if` on measurements, conditions of loops that a measurement controls, rejection of unsupported constructs, IR shape, stats/depth | 64 |
| `expect.rs` | promises: every form, broken functions, exact phase, 20 qubits with and without a ket, sizes that are too large, malformed promises, the status of each promise | 40 |
| `logic.rs` | `&&` and `\|\|`: truth tables, the order of the operators, types, what a known and a measured left side do with a division by zero, a measurement, a gate and a moved qubit on the right side, long chains | 19 |
| `gates.rs` | every gate against its matrix in all three simulators, known decompositions as promises, operands, angles, functions with the name of a gate; `U` with three different angles, its global phase and its three gates | 14 |
| `registers.rs` | the registers of the output: names, order, reserved names, random programs | 7 |
| `optimizer.rs` | pass behaviour + randomized statevector equivalence (2 × 400 circuits) | 17 |
| `modules.rs` | `import` and `pub fn`: the complete text of every error, paths and links, files that several others import, the same circuit as in one file, ownership and promises across files | 41 (the tests with links need rights that Windows does not give to everyone, and say so) |
| `cli_modules.rs` | programs with several files with the real binary: every command, JSON, `-o`, files without `main` | 9 (one more only on Linux and macOS) |
| `project.rs` | `qclang.toml`: which file counts, imports in the project and out of it, links, the complete text of every error, places with every line ending, the path of `main`, files that cannot be read, every command | 23 (one more only on Linux and macOS; the tests with links as in `modules.rs`) |
| `new_build.rs` | `qclang new` and `qclang build` with the real binary: every file of a new project, which builds as it is; names and folders that are refused; the same output as `compile`; a failed build leaves no old output; a wrong `main`; no link leads out of the project | 18 (one more only on Linux and macOS; one test with a link to a file as in `modules.rs`) |
| `std_library.rs` | the [rules](rfc-stdlib-and-modules.md#rules-for-every-function) for `std/`: every promise is kept, every public function has a comment and promises with `exactly` (without it only if the function measures), and every gate matters | 5 |
| `stage2.rs` | the [Stage 2 pass mark](#stage-2-tests): textbook programs, and broken versions of them | 3 |
| `lessons.rs` | the [lessons](../../playground/README.md#lessons) of the playground: starts, steps on the way, and solutions | 5 |
| `golden.rs` | `examples/*.qc`, `examples/modules/*.qc`, `tests/golden/*.qc`, `tests/*.qc` and `tests/stage2/*.qc` vs. checked-in `.qasm`; structural QASM checks | 6 |
| `ui.rs` | `tests/ui/fail/*.qc` and `examples/invalid/*.qc` must fail with the expected error | 2 (38 programs) |
| `src/bin/qclang.rs` | which release `qclang update` chooses: versions compared as numbers, never an older one; which answers mean yes | 4 |
| `src/update.rs` | which program belongs to pip; releases, checksums, redirects, new attempts and errors, with a local server instead of GitHub; what leaves the archive | 18 (one only on Linux and macOS) |
| `update.rs` | `qclang update` with the real binary: from pip, from an archive, wrong options. Never uses the network | 4 |
| `cli.rs` | the real `qclang` binary: exit codes, formats, most commands, options without effect, promises, colours, `--quiet`; every invalid program shows its place, line, caret and hint; where `compile` writes, and that no command writes an output through a link | 51 (one only on Windows) |
| `diagnostics.rs` | the complete text of typical errors, and of the example in both READMEs for users | 18 |
| `execution.rs` | execution providers, and the state after every gate compared with Qiskit; the Qiskit ones only if `QCLANG_PYTHON` is set; the files of the Python bridge | 17 |
| `ibm.rs` | `--provider ibm` with a stand-in for IBM's SDK, so without an account and without contact to IBM: credentials, hidden keys and CRNs, failed jobs, a lost connection, what the devices reject, the limit for the QPU time, no job if its result cannot be saved. Needs Python; some tests also run with the real packages if `QCLANG_PYTHON` is set | 12 |
| `src/diagnostic.rs` | layout, tabs and wide letters, control characters, suggestions for misspelled names | 11 |
| `src/statevector.rs` | exact simulation: `tests/teleport.qc` in all four branches, broken versions of it, measured `if`, rotations, limits | 25 |
| `src/disk.rs` | the forms in which Windows writes a path | 2 (only on Windows) |
| `src/scaffold.rs` | names that Windows uses for devices | 1 |
| `src/execution/`, `src/highlight.rs`, `src/program.rs` | unit tests | 23 |

Helpers are in `tests/common/`. `statevector.rs` is an **independent** simulator that parses emitted OpenQASM text. It deliberately shares no code with the compiler.

## Golden files

* `examples/*.qc` → `examples/*.qasm`, and the same in `examples/modules/`, `tests/` and `tests/stage2/` (compiled without `-O`)
* `compiler/tests/golden/*.qc` → `*.qasm`; a `.O.qc` suffix compiles with `-O`

After an intentional output change:

```bash
UPDATE_GOLDEN=1 cargo test --test golden
git diff -- examples tests compiler/tests/golden    # review every change
```

## Expected-failure programs

Each file in `compiler/tests/ui/fail/` (and `examples/invalid/`) starts with:

```rust
// expect-error: used after measurement
```

The test passes only if compilation fails with an error that contains that text. The CLI uses the same convention:

```bash
qclang test compiler/tests/ui/fail
qclang test tests          # the original sample programs
qclang test examples
qclang test examples/modules      # a program with several files
qclang test std                   # the promises of the library
```

## Adding a test for a bug fix

1. Reproduce the bug with the smallest program.
2. Add a test in the matching suite with a `// Regression:` comment that describes the old behaviour.
3. For language features, add both a valid and an invalid example.
4. Make sure the test fails without your fix.

## Stage 1 tests

[`tests/stage1/`](../../tests/stage1/README.md) scores the compiler against Qiskit: 16 feature tests, 6 unsafe programs, and every sample in `tests/` and `examples/`.

```bash
.venv/bin/pip install -r tests/stage1/requirements.txt     # .venv\Scripts\pip on Windows
cargo build --manifest-path compiler/Cargo.toml
.venv/bin/python tests/stage1/run.py
```

CI runs it as a separate job on every branch and pull request. That job fails until everything passes.

## Stage 2 tests

[`tests/stage2/`](../../tests/stage2/README.md) holds a Bell pair, teleportation and Deutsch-Jozsa with promises. `stage2.rs` breaks their gates and checks that `check` and `compile` stop with the right error.

```bash
cargo test --test stage2 -- --nocapture --test-threads=1     # prints the score
```

`cargo test` includes these tests. CI also runs them as a separate job, "Stage 2 pass mark", next to "Stage 1 score". Both write their score on the summary page of the run.

## WebAssembly tests

The tests in [`wasm/`](../../wasm/README.md) check the JSON for JavaScript. The same 19 tests run natively and in Node:

```bash
cd wasm
cargo test
cargo test --release --target wasm32-unknown-unknown
```

`parity.mjs` compares the WebAssembly bundle with a native build on every `.qc` file in the repository. All text must be the same, and numbers may differ by at most 1e-12:

```bash
node wasm/build.mjs nodejs
node wasm/parity.mjs
```

## Playground tests

They open the built page of [`playground/`](../../playground/README.md) in the installed Chrome. One of them compares what the page shows with what the compiler returns, for every `.qc` file in the repository. Others go through the five lessons: every start breaks its promises as intended, and every solution keeps them. `compiler/tests/lessons.rs` checks the same natively, so `cargo test` includes it.

```bash
cd playground
npm ci
npm run wasm && npm run build
npm test
```

Last recorded run (2026-12-26): 52 tests passed in Chrome, Edge, Firefox 162 and WebKit 27.2 on Windows.

## Website tests

[`website/`](../../website/README.md) has the [home page](https://asmodeus14.github.io/qclang/) and turns the pages in `docs/` into the [documentation site](https://asmodeus14.github.io/qclang/docs/). Its tests compare the words that it colours with those of the compiler, and check how links and titles are converted. A link to a missing file stops the build.

```bash
cd website
npm ci
npm test
npm run build
```

CI then puts the home page, the documentation and the playground together as they are published. `website/scripts/check-site.mjs` follows every link in the result, and checks that each page of the documentation is in the menu and in the search index. `playground/tests/site.test.mjs` opens it in Chrome: the way from one part to the next, light and dark, old links to the playground, copied links, saved programs, and addresses that do not exist.

```bash
cd website && npm run site
node scripts/check-site.mjs ../_site
cd ../playground && npm run test:site
```

## Python package tests

`python/test_wheel.py` installs a wheel in a new virtual environment, without a network. It runs 16 commands and checks their exit status, compares `bell.qasm` with the expected file, and lets the installed `qclang` test every sample folder. With `--native`, all 16 commands must also give the same text and write the same files as a normal build.

```bash
pip install maturin
maturin build --release --out dist
cargo build --manifest-path compiler/Cargo.toml
python python/test_wheel.py "dist/*.whl" --native compiler/target/debug/qclang     # qclang.exe on Windows
```

`release.yaml` does this for Windows and Linux on every version tag, and on pull requests that change the packages. The Linux wheel is built in the `manylinux2014` container of maturin, so it runs with glibc 2.17 or newer.

## Independent QASM validation

`script/validate_qasm.py` uses `qiskit.qasm3.loads` (the `qiskit-qasm3-import` package) to parse every checked-in `.qasm` file. It also compares the ideal statevectors of the Bell, GHZ and register-loop examples, of the functions in `std`, and of the example with several files with analytic results, and the matrix of `u_gate.qasm`, with its global phase, with Qiskit's `UGate`.

```bash
python -m venv .venv
.venv/bin/pip install qiskit qiskit-qasm3-import   # .venv\Scripts\pip on Windows
.venv/bin/python script/validate_qasm.py
```

CI runs this script on every branch and pull request, in the job "Stage 1 score". The compiler itself does not depend on Qiskit.

Last recorded run (2026-12-30, Qiskit 2.6.3, qiskit-qasm3-import 0.6.0): 25 files parsed, 5 statevector checks and 1 matrix check, 0 failures.

## Links in the documentation

`script/check_links.py` checks that every relative link and image in the Markdown files leads to a file, and to a heading if it names one. It needs only Python and takes about a second. It does not open links to other websites.

```bash
python script/check_links.py
```

CI runs it in the job "Stage 1 score" too. A broken link makes that job fail.

## Full quality gate

```bash
cd compiler
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo build --release
cd ../runtime && cargo build
cd ../wasm && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd ../playground && npm ci && npm run wasm && npm run build && npm test
cd .. && python script/check_links.py
```

CI (`.github/workflows/ci.yml`) runs the compiler's part on Linux and Windows, plus `qclang test` on `tests/`, `tests/stage2/`, `examples/` and `examples/invalid/`. A separate job on Linux, "WebAssembly and playground", runs the WebAssembly tests, `parity.mjs`, the playground tests in Chrome and the [website tests](#website-tests). The other browsers are only tested by hand.
