# Contributing to QCLang

Thank you for helping! QCLang wants to be a quantum language that you can trust, so correct results and honest documentation matter more than many features.

Good places to start:

* Try the [playground](https://asmodeus14.github.io/qclang/playground/) and its lessons, and [tell us where you got stuck](https://github.com/Asmodeus14/qclang/issues/new/choose).
* Pick an issue with the label [`good first issue`](https://github.com/Asmodeus14/qclang/labels/good%20first%20issue).
* Ask a question in the [discussions](https://github.com/Asmodeus14/qclang/discussions).

## Reporting bugs

Open an [issue](https://github.com/Asmodeus14/qclang/issues/new/choose) with the smallest program that shows the problem, the exact command, what you got and what you expected.

The worst kind of bug is a **wrong circuit without an error**: the compiler accepts a program, but the output does not do what the source says. Please say so in the title.

Report security problems privately, as [SECURITY.md](SECURITY.md) explains.

## Setup

You need a recent stable [Rust](https://rustup.rs/). On Linux, Rust also needs a C compiler, for example from the package `build-essential`.

```bash
git clone https://github.com/Asmodeus14/qclang.git
cd qclang/compiler
cargo build
cargo test
```

| Folder | What it is |
|---|---|
| `compiler/` | The compiler and the `qclang` program (Rust) |
| `wasm/` | The same compiler for JavaScript (Rust, WebAssembly) |
| `playground/` | The page with the editor and the lessons (TypeScript) |
| `tests/`, `examples/` | Sample programs, and the Stage 1 and Stage 2 tests |
| `python/`, `pyproject.toml` | The package for `pip install qclang` |
| `docs/` | The documentation |
| `website/` | The [home page](https://asmodeus14.github.io/qclang/), and what turns `docs/` into the [documentation site](https://asmodeus14.github.io/qclang/docs/) (Astro) |
| `benchmarks/stage3/` | The bug contest. Its bugs, rules and results are fixed, so please do not change them |

There is no Cargo workspace at the top. Run `cargo` inside `compiler/` or `wasm/`.

## Tests

You only need the tests for the part that you change. CI runs all of them on every pull request.

**Compiler.** Always run these:

```bash
cd compiler
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

CI uses the newest stable Rust, whose Clippy can find more than an older one. `rustup update` avoids surprises.

**Stage 1** compares the compiled programs with Qiskit. It needs Python 3.10 or newer. Start in the top folder:

```bash
python -m venv .venv
.venv/bin/pip install -r tests/stage1/requirements.txt     # .venv\Scripts\pip on Windows
cargo build --manifest-path compiler/Cargo.toml
.venv/bin/python tests/stage1/run.py                       # .venv\Scripts\python on Windows
```

**Stage 2** breaks textbook programs and checks that their promises notice. `cargo test` includes it. This prints the score:

```bash
cd compiler
cargo test --test stage2 -- --nocapture --test-threads=1
```

**WebAssembly.** You need [Node.js](https://nodejs.org/) 20.19 or newer, and once:

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.131 --locked
```

Then, in the top folder:

```bash
cd wasm
cargo test
cargo test --release --target wasm32-unknown-unknown
cd ..
node wasm/build.mjs nodejs
node wasm/parity.mjs             # compares it with the normal build on every .qc file
```

**Playground.** It needs the WebAssembly tools from above and Google Chrome:

```bash
cd playground
npm ci
npm run wasm
npm run build
npm test
```

**Python package.** It puts the program into a wheel. The test installs it in a new virtual environment and compares it with the normal build:

```bash
pip install maturin
maturin build --release --out dist
cargo build --manifest-path compiler/Cargo.toml
python python/test_wheel.py "dist/*.whl" --native compiler/target/debug/qclang     # qclang.exe on Windows
```

[docs/development/testing.md](docs/development/testing.md) says what every test covers.

## Rules for changes

* **A correct result or a clear error.** Never weaken a type or ownership check to make a program compile, and never skip something silently.
* A bug fix needs a test that fails without it. A language feature needs a valid and an invalid example.
* If you change the generated OpenQASM on purpose, run `UPDATE_GOLDEN=1 cargo test --test golden` and look at every difference.
* Update the documentation in the same pull request, and [implementation-status.md](docs/development/implementation-status.md) if a feature changes.
* New gates and new syntax need an issue first, so that we can agree on them before you write code.

[docs/development/contributing.md](docs/development/contributing.md) lists which files belong to which kind of change.

## Pull requests

* Branch from `master`, and keep one topic per pull request.
* Write commit messages in the imperative ("Add a hint for `&&`"), with at most 72 characters in the first line.
* Issues are not reserved or assigned in advance. Open a pull request when your fix is ready; the issue is linked and assigned once the pull request is open.
* Some AI assistance is fine if you understand the code. Say in the description what changed, why, and how you tested it. Where possible, keep AI attribution lines out of commit messages.
* Use the standard `rustfmt` style. An `#[allow(...)]` needs a comment that explains it.

Everyone follows the [code of conduct](CODE_OF_CONDUCT.md). Contributions are under the [Apache License 2.0](LICENSE).
