# Changelog

All notable changes to the **QCLang** project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.6.0] - 2027-01-02

`qclang new` makes a project, and `qclang build` compiles and checks it. `compile`, `run` and `test --report` do not replace the file behind a link anymore.

### Coming from 0.5.1
Programs do not have to change, and the OpenQASM output is the same. Two things that worked before are an error now:

- **A link with the name of an output,** for `compile`, `run` and `test --report`. Delete the link, or use `compile -o` with another folder.
- **A link as the folder after `compile -o`.** Name the folder that it leads to.

If other people use your project with 0.5.0 or 0.5.1, leave `main` out of `qclang.toml`. It is an error there.

### Added
- **`qclang new <PATH>`** makes a project with `qclang.toml`, a first program with a promise, and a `.gitignore`. The folder has to be new or empty.
- **`qclang build`** compiles the program of the project around the current folder, checks all its promises, and writes `target/<name>.qasm`. If the build fails, the output of an earlier one is removed, so that it does not look like the new one. Nothing outside the project is written, also if the project has links in it.
- **`main`** in `qclang.toml` names that program. In 0.5.1, this key was an error.

### Changed
- `compile -o` does not accept a link to a folder anymore. Name the folder that it leads to. Links further up in the path still work.
- If an import leads out of the folder of the program, the hint also names `qclang.toml`.

### Fixed
- If there was a link with the name of an output, `compile`, `run` and `test --report` replaced the file that it leads to. Now this is an error, and nothing is written. `run --provider` notices it before the program is run or submitted.
- Promises with 20 digits that start with 1, such as `expect 11111111111111111111: 100%`, were an error, and only worked as `|11111111111111111111>`.

### Not in this version
- `[dependencies]` in `qclang.toml`, and `qclang fetch`.
- `check`, `test` and `run` for a whole project. They need the name of a file or a folder.
- The constant `PI` and the remainder `%`.
- The gates `CU`, `U1`, `U2` and `U3`. `P(λ, q)` is the same as `U1`, and `U` can replace `U2` and `U3`.
- Importing a `struct` or a `type` from another file. Only functions can be imported.

## [0.5.1] - 2026-12-31

`--provider ibm` reports errors better, and does not submit circuits that IBM's devices reject. The language and the output of the compiler are the same as in 0.5.0.

**`--provider ibm` is still untested on real IBM Quantum hardware.** The changes to it are tested with a stand-in for IBM's SDK. The simulators `qiskit-sim` and `ibm-fake` are tested with `qiskit-ibm-runtime` 0.45.1, 0.50.0 and 0.53.0.

### Coming from 0.5.0
Programs do not have to change. If you use `--provider ibm` with a saved account, check `QISKIT_IBM_INSTANCE`: it had no effect before, and now it decides which instance runs the job and pays for it.

### Added
- **`qclang run --max-execution-time <SECONDS>`** lets IBM cancel a job after this many seconds of QPU time. The time in the queue does not count. Only for `--provider ibm`.
- Links to the website, the documentation and the playground show a preview image in chats and on social networks.

### Changed
- `--provider ibm` stops with an error before it submits a circuit with an `if` inside another `if`, or with a measurement or a reset inside an `if`. IBM's devices do not support these. `local` and `ibm-fake` still run them.
- The link "Documentation" on [PyPI](https://pypi.org/project/qclang/) leads to the [documentation site](https://asmodeus14.github.io/qclang/docs/). Before, it led to the files on GitHub.

### Fixed
- `QISKIT_IBM_INSTANCE` had no effect with a saved account. Now it replaces the instance of that account.
- The CRN of an instance, which contains the ID of the account, could appear in errors and log messages of IBM's SDK. It is shown as `crn:***` now.
- For a job that failed, `run` and `job` said that the result is not ready yet. Now they show the reason that IBM gives.
- If the connection fails while `run` waits for a job, the error says how to get the result later.
- The documentation listed `if` in the OpenQASM 3 output as missing, although it is implemented. The diagram of the pipeline did not show modules.

## [0.5.0] - 2026-12-30

Programs can have several files, and use functions of the library `std` that comes with the compiler. `&&`, `||` and the gate `U` are new. Some loops that depend on a measurement compiled to a wrong circuit, and are errors now.

### Coming from 0.4.1
Programs do not have to change, with these exceptions. The output of all others is the same as in 0.4.1.

- **Some loops that depend on a measurement are errors now.** In 0.4.1, they compiled without an error and could give a wrong circuit, such as `while (measure(q[i]) == 1) { i += 1; }`. Use a `for` loop with a fixed range and an `if` on the result inside it. The details are under "Fixed" below.
- **A file called `qclang.toml` now means something,** also in a folder above the program. If there is a mistake in it, no program in its folder or below compiles. In 0.4.1, the file was ignored.
- **`qclang check` and `qclang test` accept a file without `main`,** so a script cannot use them any more to find a missing `main`. `compile` and `run` still need one.

### Added
- **`import`:** `import "lib/adders.qc";` makes the functions of another file available, called with the name of the file in front: `adders::half(a, b);`. `as` gives a module another name. Files are found in the folder of the program and below. A cycle, a missing file, two modules with the same name and a path that leaves the folder are errors with the new tag `error[import]`. See [Modules](docs/language/modules.md).
- **`pub fn`:** other files can only call functions with `pub` in front. Inside its own file, every function can be called as before.
- **The library `std`** is part of the program and needs no installation. Its first two functions are `gates::ccz` (`import std::gates;`) and `states::ghz3` (`import std::states;`). It also works in the playground. See [the library](docs/language/standard-library.md).
- **`qclang.toml`** describes a project, with a `name` and optionally a `version`. Programs in its folder can import every file of the project, also from a folder next to their own: `app/main.qc` can import `../lib/adders.qc`. Without this file, nothing changes. A mistake in it is an `error[project]` for every program of the project. See [projects](docs/language/modules.md#projects-with-several-folders).
- **`&&` and `||`:** the right side is skipped if the left side already decides the result, so `n != 0 && 10 / n > 1` never divides by zero, and `i < 3 && r == 1` tests one measured bit. If the left side depends on a measurement, the right side is calculated in any case, and cannot contain a gate or a measurement. `&` and `|` stay as they are and always calculate both sides. See [`&&` and `||`](docs/language/classical-control-flow.md#-and-).
- **The gate `U(theta, phi, lambda, q)`** is every gate on one qubit, with the matrix and the global phase of `UGate` in Qiskit. The output has the three gates `p(lambda)`, `ry(theta)` and `p(phi)` for it, and they count as three gates. `-O` has no rules for `P` and `RY` yet, so it does not merge them. A function called `u` or `U` replaces it, so older programs keep their meaning. See [`U`](docs/language/quantum-operations.md#u-every-gate-on-one-qubit).
- An error in an imported file shows that file, its line, and where it was imported. An error can also show lines of two files.
- For the WebAssembly build, every place in the result has the field `file`.

### Changed
- `qclang check` and `qclang test` accept a file without `main`, so that a module can be checked alone. Before, this was an error.
- The hint for `CCZ` names `gates::ccz` of the library. For `U2` and `U3`, hints lead to `U`.
- The hint for an `if` that tests several measured bits also says that a variable can depend on a measurement.
- The output of `qclang check --ast` has new fields: `imports`, and `public` for each function.
- A loop that a measurement controls can call functions without qubits, as in `while (r == 1) { n = add(n, 1); }`. Before, this was an error that called them quantum operations.

### Fixed
- **Conditions in a loop that a measurement controls were ignored,** and the circuit could be wrong without an error:
  - `while (measure(q[i]) == 1) { i += 1; }` measured only once in the output. A gate, a measurement or a call with a qubit in the condition of such a loop is an error now, also after `&&` and `||`, and when a measured `break` or `continue` ends the loop.
  - After `while (r == 1) { if (v = true) { } }`, the compiler still used the old value of `v`, so the gates of a later `if (v)` disappeared. The same happened in an `else if`, in the condition or range of an inner loop, and in the condition of the loop itself. `v` now depends on the measurement, as it always did after `while (r == 1) { v = true; }`.
- A variable that is declared inside such a loop does not change a variable outside with the same name any more. Using the outer one after the loop could be an error before.

### Not in this version
- The constant `PI` ([#49](https://github.com/Asmodeus14/qclang/issues/49)) and the remainder `%` ([#53](https://github.com/Asmodeus14/qclang/issues/53)).
- The gates `CU`, `U1`, `U2` and `U3`. `P(λ, q)` is the same as `U1`, and `U` can replace `U2` and `U3`.
- `main` and `[dependencies]` in `qclang.toml`. They are an error that says so.
- Importing a `struct` or a `type` from another file. Only functions can be imported.

## [0.4.1] - 2026-12-29

`qclang update` checks what it installs and asks first, and options that would do nothing are an error now. The language and the output of the compiler are the same as in 0.4.0.

### Coming from 0.4.0
Programs do not have to change. Scripts may have to:

- **`qclang update --latest` and `--tag` need `--yes` in a script.** Without an answer, they change nothing and end with status `0`.
- **An option without effect stops `qclang run` and `qclang benchmark`** with status `2`. Remove the option.

### Changed
- **`qclang update` compares the SHA-256 checksum** of the download with the one that GitHub lists for the file. If they differ, or if GitHub lists none, it installs nothing.
- **`qclang update` asks `[y/N]`, and only `y` or `yes` continues.** Enter and the end of the input mean no; before, they meant yes. The new option `--yes` installs without a question. With `--quiet`, only the question, warnings and errors are shown.
- **`qclang update` does not replace a program that pip installed.** It stops with status `1` and names the command for pip. Before, it replaced the program, and pip still listed the old version.
- `qclang update` copes better with a bad connection: it waits up to 60 seconds for an answer instead of 30, tries twice more if the connection breaks, and says when to try again if GitHub's request limit is reached. It accepts only HTTPS and the hosts of GitHub.
- `qclang update --tag` also accepts a version without `v`, and cannot be used together with `--latest`. On systems without releases, such as macOS, `update` stops with an error.
- **`qclang run` rejects options without effect:** `--shots`, `--backend`, `--optimization-level`, `--no-wait` and `--timeout` without `--provider`, and all of them except `--shots` with `local` and `qiskit-sim`. `--timeout` cannot be used with `--no-wait`. Before, they were ignored.
- `qclang benchmark -i 0` is an error. Before, it ran one iteration.
- The Qiskit helper script runs from a private temporary directory for each run, which is removed at the end.

### Fixed
- On Windows, `qclang update` left two files in the folder for temporary files if another `qclang` was still running. The next update removes them now.

### Added
- The documentation describes how to [uninstall](docs/getting-started/installation.md#uninstalling) QCLang, how to find [another `qclang`](docs/getting-started/installation.md#more-than-one-qclang) on the `PATH` with `where.exe` or `which -a`, and [which Python](docs/cli/configuration.md#which-python) the Qiskit providers use.

## [0.4.0] - 2026-12-29

13 more gates, functions that leave their qubits with the caller (`inout`), and OpenQASM output with the names of your variables. In CI, a promise that was too large to check can now stop the build.

### Coming from 0.3.0
Programs do not have to change. Python code that reads the results, and scripts that use `-o`, may have to:

- **Breaking: the OpenQASM 3 output has a register for each variable**, instead of one `q` and one `c`. In Python, replace `result[0].data.c` with `result[0].join_data()`. The counts are the same as before.
  - **`data.c` can be wrong without an error.** If a program has a variable `c` next to other measured variables, `data.c` still exists, but holds only the bits of that variable.
  - The [execution model](docs/runtime/execution-model.md#registers) describes the names.
- **`compile -o DIR` moves some files.** Programs from different directories always keep the directories below their common one, so `a/x.qc b/y.qc` go to `DIR/a/` and `DIR/b/`. A single program, or several from one directory, are written to the same place as before.
  - If two programs would still write the same file, for example because one is named twice, `compile` writes nothing and ends with status `1`. This also holds without `-o`. See [`compile`](docs/cli/commands.md#several-files-in-one-directory).

### Fixed
- `qclang compile a/x.qc b/x.qc -o out` wrote both programs to `out/x.qasm`, kept only the second one, and ended with status `0`. With `-f json`, this could hide a promise that was not checked. Now the output is in `out/a/x.qasm` and `out/b/x.qasm`.

### Changed
- Hints say what to write for some typical mistakes: `&` and `|` instead of `&&` and `||`, a type after `let r`, and `range(0, 3)` instead of `0..3`. For some gates that QCLang does not have, such as `CCZ` and `SXdg`, they show other gates that do the same.
- `qclang test` shows a warning on stderr for each promise that was not checked, and counts them in its summary: `1 passed, 0 failed, 1 promise not checked`. Before, it did not mention them.

### Added
- **13 gates:** `Sdg`, `Tdg`, `SX`, `P(θ, q)`, `CY`, `CZ`, `CH`, `CP(θ, c, t)`, `CRX(θ, c, t)`, `CRY(θ, c, t)`, `CRZ(θ, c, t)`, `CCX` (Toffoli) and `CSWAP` (Fredkin). If a program has its own function with one of these names, the function replaces the gate in the whole program, so older programs keep their meaning. Names such as `CX`, `Toffoli` and `CU1` get a hint with the right gate. See [Quantum operations](docs/language/quantum-operations.md#gates).
- **`--fail-on-unchecked`** for `qclang check` and `qclang test`: the exit status is `1` if a promise was not checked, for example because it is too large. An error on stderr says so, also with `--quiet`.
  - `test_report.json` has a new field `promises` with the numbers `kept` and `unchecked`.
- `inout` parameters for `qubit` and `qreg[n]`: `fn plus(inout q: qubit) { H(q); }`, called as `plus(q[0]);`. The function works like a gate, and the qubit stays with the caller. A function that measures, moves or returns such a qubit is an error, and so is a call that gets the same qubit twice. In a promise, the result is the `inout` parameters and then the returned value. See [Affine ownership](docs/language/affine-ownership.md#10-inout-qubits-come-back).
- **`pip install "qclang[qiskit]"`** also installs Qiskit 2 and the other Python packages that `qclang run` needs for `qiskit-sim`, `ibm-fake` and `ibm`. `pip install qclang` still installs nothing else. The new page [QCLang for Qiskit users](docs/runtime/qiskit.md) shows how to load and run a program.

## [0.3.0] - 2026-12-26

The compiler now either produces a correct circuit or stops with an error that names the problem. It also checks what your functions promise, runs in the browser, and has a Python package.

In short, in the order of the [stages](docs/development/ROADMAP.md#stages):

1. **Correct results.** Many programs used to compile to a wrong circuit without a warning. They now work or are rejected, and the output is OpenQASM 3. The [report of November 2026](docs/development/FINAL_REPORT.md) describes the first half of this work.
2. **Promises.** `given 00 expect |00> + |11>` next to a function says what it does, and every build checks it with an exact simulation.
3. **Bug contest.** QCLang caught 19 of 20 real quantum bugs; Guppy and Q# caught all 20. QCLang did not reach its pass mark. See [RESULTS.md](benchmarks/stage3/RESULTS.md).
4. **Playground.** The compiler and five lessons run [in the browser](https://asmodeus14.github.io/qclang/playground/).
5. **Packages.** `pip install qclang`, and a single program to download for Windows and Linux.

### Coming from 0.2.1
- The output is OpenQASM 3. Tools that only read OpenQASM 2.0 cannot use it.
- The compiler rejects many programs that 0.2.1 accepted, because it compiled them to a wrong circuit. Qubit ownership is enforced for the first time.
- `qclang` ends with status `1` when something fails, so scripts and CI notice it.
- `-f json`, `-f qir` and `-f both` write what their names say. They used to write only OpenQASM.
- If you install with pip, update with `pip install --upgrade qclang` and not with `qclang update`.

### Fixed (silent miscompilations)
- `RX`/`RY`/`RZ` always emitted angle `0`; angles are now evaluated at compile time.
- `if`/`else` emitted **both** branches. Conditions are now evaluated at compile time, and only the taken branch is lowered.
- `qfor` and `qif` bodies were silently dropped. `qfor` now unrolls like `for`; `qif` is rejected with an error.
- `range(a, b, step)` ignored `step`.
- Assignments (`x = …`, `x += …`) had no effect on compile-time values used later.
- Gates on a whole register (`H(q)`) were dropped. Single-qubit gates now apply to every element.
- Every function was emitted into one circuit with clashing qubit numbers. Only `main` is now lowered; other functions are pasted in where they are called.
- Operations through struct/tuple fields and on unresolved operands were dropped silently. They are now lowered or rejected.
- `-O` deleted every gate of a measurement-free circuit.
- `CNOT(q, q)` produced invalid OpenQASM (`cx q[0], q[0]`).
- An int stored in a float struct field, tuple element or later-defined float alias stayed an int, so `RX(p.a / 2, q)` could emit angle `0`.
- Values a `cbit` cannot hold (`c = 1`, `c[0] = r`) and array initializers (`mut int a[2] = 7;`) were ignored. They are now errors.
- A function named like a gate was ignored, because `h(a)` always means the gate. Such names are now errors.
- Code after a loop could be dropped if the loop had a `break` or `continue` that depends on a measurement. Such code is now lowered or rejected.
- Comparing tuples, arrays or structs that hold measured bits, or that list the same fields in another order, gave a fixed wrong answer. Ints above 2^53 were compared as floats.
- `if (r == 1) { c = 1; }` and the same assignment in a `while` were ignored with only a warning. They are now errors.

### Fixed (type safety and diagnostics)
- Very deeply nested code and very long expressions overflowed the stack. They are now errors: at most 200 levels, and 1,000 operators in one expression.
- The hint for a wrong global phase suggested leaving out `exactly`, which can hide a real mistake. It now says when the phase matters.
- Affine ownership was not enforced at all: the ownership checker existed but was never called. Cloning, use after measurement, double measurement and duplicate gate operands are now errors, including across branches and loops. The IR verifier re-checks linearity on the unrolled circuit.
- A qubit moved out of a register through a computed index (`q[i]`) could still be used. It is now tracked exactly.
- A branch that returns no longer counts against the code after it: `if (n == 0) { return q; } H(q);` is accepted.
- Lexical errors were printed but did not stop compilation.
- Token line numbers were off by one at the start of a line.
- `true`/`false` were not recognised.
- Conditions, call arguments, return values, gate operand types and index assignments are now type-checked. Calling a function defined later in the file no longer fails.
- Parser recovery no longer skips the following function. Tuple destructuring and top-level statements are reported instead of silently discarded.
- The spurious "return statement checking not implemented" warning is gone.
- `qclang update --latest` could replace a newer program, built from source, with an older release. It now compares versions as numbers and never goes back. `--tag` can still install any release.
- The help for `--backend` gave `ibm_brisbane` as an example. It now points to `qclang backends`, which lists the devices that you can use.

### Changed
- A function that drops a qubit whose gates cannot affect any measured or returned result is now an error: `qubit 'q' is dropped, so its gates have no effect`. `main` is not checked. See [docs/language/affine-ownership.md](docs/language/affine-ownership.md#9-gates-need-a-purpose).
- **`if`/`else` on a measurement result works.** It becomes a real OpenQASM 3 `if (c[0] == true) { ... } else { ... }`. The condition can test one measured bit against 0 or 1; use nested `if`s to test several. A qubit measured or moved in either branch cannot be used afterwards. The sample `tests/teleport.qc` now compiles and teleports any state.
- **User functions work.** Each call is replaced by the function's body, with its own variables and new qubits. Functions can take and return qubits, registers, structs and classical values. Direct and mutual recursion are errors.
- The CLI exits with status `1` on failure (previously always `0`).
- `check` runs the whole compiler, so it fails whenever `compile` does. It used to skip lowering and accept `if` on a measurement, `qif` and out-of-range indices. It also prints warnings now.
- `qclang test` actually compiles programs and compares them with `.qasm` files. It previously printed a hard-coded table of PASS results.
- `-f json` writes statistics, warnings and QASM; `-f qir` writes a labelled internal-IR dump; `-f both` writes both. All formats previously wrote QASM.
- **The compiler now emits OpenQASM 3 only.** Output uses `stdgates.inc`, `qubit[n] q;`, `bit[n] c;` and `c[i] = measure q[j];`. OpenQASM 2.0 output has been removed. `SWAP` is now a single `swap` instead of three `cx`, so its gate count and depth are 1 instead of 3.
- The Qiskit-based providers (`qiskit-sim`, `ibm-fake`, `ibm`) read OpenQASM 3 and need the `qiskit-qasm3-import` Python package. `qclang providers` reports it when it is missing.
- OpenQASM output: registers are sized to what is allocated (omitted when empty), and `|1>` preparation is emitted at the allocation point.
- `run` reports real circuit depth (previously the gate count).
- The CLI has a plain, `cargo`-like look without the banner, the progress bars and the boxes. Progress, warnings and errors go to stderr, and results to stdout. `--show` prints exactly the generated code. `--no-color` and `--silent` still work.
- `qclang test` in a directory without programs, a cancelled hardware job and a failing program piped into `qclang repl` say why they failed and exit with status `1`.
- On Linux, `qclang update` uses `rustls`. The program no longer needs OpenSSL, and building it no longer needs `pkg-config` and `libssl-dev`. On Windows, it no longer needs the Visual C++ runtime (`VCRUNTIME140.dll`).
- `info` reports the correct license (Apache-2.0) and the host architecture.
- One version source (`Cargo.toml`) for the library and the CLI.
- The optimizer iterates gate cancellation and dead-qubit elimination to a fixed point; nested pairs such as `H X X H` cancel.
- The experimental simulator honours `|1>` initialisation and supports Y, Z, S, T, RX, RY, RZ and SWAP.

### Added
- **Playground.** `playground/` is a static page to write, check and run QCLang in the browser: an editor that marks errors and promises, exact probabilities and amplitudes with their phases, the OpenQASM 3 code, and links that contain the program. See [playground/README.md](playground/README.md).
- **Five lessons in the playground.** One qubit, entanglement, teleportation, Deutsch-Jozsa and Grover: repair a program until its promises are kept. The scratchpad and every lesson keep their own program.
- **Python package.** `pip install qclang` installs the program from PyPI, from this version on. The wheels for Windows and Linux (x86-64) contain the same program as the download and no Python code. The Linux wheel needs glibc 2.17 or newer.
- **WebAssembly build.** `wasm/` compiles the compiler, the promise checker and the exact simulator for JavaScript, without a server. `check_and_compile` returns OpenQASM, diagnostics with positions and the status of every promise. `simulate` returns the exact probabilities and states. See [wasm/README.md](wasm/README.md).
- The library has a feature `cli`, on by default. Without it, it needs no operating system.
- **Diagnostics with source lines.** Every error and warning shows `file:line:column`, the source line with a caret, related places such as where a qubit was measured, and a hint. Broken promises also show the expected and the actual result. `Compiler::build` returns them as `Diagnostic` values.
- `--color=auto|always|never`. stdout and stderr are looked at separately, so `2> log.txt` never contains colour codes, and `NO_COLOR` is respected.
- `--quiet` prints only warnings, errors and results.
- **Promises.** `given 00 expect 00: 50%, 11: 50%` between the header and the body of a function says what it does, and every build checks it with an exact simulation. The result can be percentages, an exact state (`|00> + |11>`) or `same as` another function. `given any` covers every input in one check. `exactly` also compares the global phase. A promise that is too large to simulate is reported and counted as not checked. See [docs/language/promises.md](docs/language/promises.md).
- `-> type` can be left out for a function that returns nothing.
- **Execution providers** (`qclang run --provider ...`): `local` (built-in simulator, multi-shot counts), `qiskit-sim` (Qiskit ideal simulation), `ibm-fake` (noisy local models of IBM devices) and `ibm` (IBM Quantum hardware via Qiskit Runtime; experimental, never tried on the live service). New commands `qclang job <id>`, `qclang backends` and `qclang providers`. Results are printed as a histogram and saved to `<file>.counts.json`. The Qiskit-based providers use an embedded Python bridge; see `docs/runtime/ibm-quantum.md`.
- Source locations in the IR: every op records the `line:column` it was lowered from, and qubits keep their source names, so errors in the unrolled circuit point at the program.
- 331 Rust tests: lexer, parser, semantics, affine ownership, lowering, promises, optimizer (including randomized statevector-equivalence tests), golden QASM, invalid programs, CLI and the lessons.
- `statevector.rs` follows every measurement result exactly, including `if` on a measured bit. It can check each branch on its own or add up probabilities over all of them, and it now simulates `RX`, `RY` and `RZ`. Promises are checked with it.
- `examples/` with golden outputs, and `script/validate_qasm.py` (Qiskit-based OpenQASM validation).
- A reorganised `docs/` tree with generated diagrams and captured CLI output.
- `tests/stage1/`: 16 feature tests compared exactly with hand-written Qiskit circuits, and 6 unsafe programs that must be rejected.
- `tests/stage2/`: a Bell pair, teleportation and Deutsch-Jozsa with promises. 16 broken versions, and all 84 ways to remove, replace or turn round a single gate, must stop the build.
- **Bug contest.** `benchmarks/stage3/` holds 20 real quantum bugs in QCLang, Guppy and Q#, chosen before any was tested. QCLang caught 19 at compile time, with 38 lines of tests. Guppy and Q# caught all 20, with 103 and 136 lines. The rule about dropped qubits, which finds the missed bug, came afterwards and does not count. See [RESULTS.md](benchmarks/stage3/RESULTS.md).
- CI workflow (`.github/workflows/ci.yml`) for Linux and Windows, on every branch and pull request.
- CI job for the WebAssembly build and the playground, and a workflow (`.github/workflows/pages.yml`) that publishes the playground on GitHub Pages from `master`.

### Removed
- The `qclang-test` demo binary (`src/main.rs`) and the unused legacy IR (`src/ir.rs`).
- The old build notes `script/Build.sh` and `script/local.txt`.
- Empty "constant folding" and "CSE" optimizer stubs (folding now happens during lowering).

### Fixed (repository)
- The `runtime` crate manifest referenced a non-existent package name and did not build.
- `.gitignore` did not ignore `target/`, and `build.rs` watched the wrong `.git` path.
- The release workflow uses maintained actions, builds the Linux program for Ubuntu 22.04 and newer, and can be tried in a pull request. It publishes on PyPI without a stored password, and only if every build succeeds and the tag matches the version.
- Issue forms, a pull request template and `SECURITY.md`, and a way to report a problem privately.

## [0.2.1] - 2026-01-30

### Added
- **Phase 2 Optimizations**: Implemented advanced optimization passes.
  - *Dead Qubit Elimination*: Automatically removes quantum operations on unmeasured qubits.
  - *Gate Cancellation*: Detects and removes redundant adjacent gates (e.g., `H` followed by `H`).
- **Self-Updater**: New `qclang update` command.
  - Connects to GitHub Releases to fetch the latest binary.
  - Interactive CLI menu to select versions or auto-update via `--latest`.
- **Professional CLI**: Complete overhaul of the command-line interface.
  - Added `qclang info` for build/repo metadata.
  - Added `qclang run` for single-step compilation and execution.
  - Implemented professional progress bars, status tables, and structured logging.
  - Added `qclang benchmark` to measure compiler throughput.
- **CI/CD**: automated release pipeline now builds, renames, and packages binaries for Windows (`.zip`) and Linux (`.tar.gz`) automatically.

> *Correction (2026-11):* in this release `qclang test` printed a fixed table of results without running anything, and `run` only simulated H/X/CNOT. See [0.3.0].

### Changed
- **Compiler Backend**:
  - `QirBuilder` rewritten to correctly handle `measure()` statements as values.
  - Fixed array indexing logic in quantum registers (`q[0]`).
- **Output**: Improved compilation summary stats (Qubit count, Gate depth, Measurement count).

> *Correction:* "Gate depth" was the gate count.

### Fixed
- **Critical Bug**: Fixed an issue where the optimizer incorrectly marked *all* qubits as dead if they were measured into a variable (e.g., `cbit c = measure(q);`), resulting in empty QASM output.
- **Workflow**: Updated GitHub Actions to use `v4` artifact actions, fixing deprecated `v3` errors.

## [0.1.4] - 2026-01-28

### Added
- **Phase 1.5 Pipeline**: Introduced Quantum Intermediate Representation (QIR) generation step.
- **Optimization Pass**: Added basic QIR optimizations (gate cancellation, constant folding).
- **Quantum Loop Syntax**: Support for `qfor` and `qif` constructs in the parser.
- **CLI Improvements**: Added `--show` flag to display compilation phases and final OpenQASM output.
- **ASCII Art**: "Quantum Cat" logo added to compiler startup sequence.

> *Correction:* "QIR" here is QCLang's internal IR, not QIR-Alliance QIR. Constant folding was an empty function. `qfor`/`qif` were parsed, but their bodies were dropped during lowering.

### Changed
- **Semantic Analysis**: Stricter enforcement of Affine Typing.
  - *Fix*: Reassigning a `qubit` variable now raises a hard semantic error.
  - *Fix*: Using a qubit after `measure()` is now correctly blocked.
- **Parser**: Updated gate application syntax to forbid assignment (e.g., `q = H(q)` is now invalid; use `H(q)`).

> *Correction:* use after `measure()` was **not** blocked: the ownership checker was never invoked. It is enforced as of [0.3.0].

### Fixed
- Fixed semantic error hints for immutable variable assignment.
- Resolved issue where `measure()` return type was not correctly inferred as `cbit`.

## Before 0.1.4
- Initial Parser and Lexer implementation.
- Basic AST structure.
- OpenQASM 2.0 code generation backbone.

> *Correction:* this entry was labelled `[0.3.0] - Previous Release`, although it is older than 0.1.4. There was no release 0.3.0 at that time.
