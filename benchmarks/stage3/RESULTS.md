# Stage 3: results

**QCLang did not reach the pass mark.** It caught 19 of the 20 bugs. Guppy and Q# caught all 20. QCLang needed far fewer test lines, but the pass mark asks for both.

| Pass mark | QCLang | Guppy | Q# | Reached? |
|---|---|---|---|---|
| Catches at least as many bugs as each rival | 19 | 20 | 20 | **No** |
| At most half of each rival's test lines | 38 | 103 | 136 | Yes: 37% of Guppy's and 28% of Q#'s |

The bug that QCLang missed is B01: a qubit in superposition is thrown away.

## All 20 bugs

* **compiler:** stopped at compile time, without a test.
* **simulator:** stopped at run time, without a test.
* **promise:** stopped at compile time by a QCLang promise.
* **test:** stopped at run time by a test.

| Bug | Mistake | QCLang | Guppy | Q# | QCLang lines | Guppy lines | Q# lines |
|---|---|---|---|---|---:|---:|---:|
| B01 | A qubit in superposition is thrown away | **missed** | compiler | simulator | 0 | 0 | 0 |
| B02 | The same qubits are passed twice | compiler | compiler | simulator | 0 | 0 | 0 |
| B03 | Scratch qubits are reset while entangled | promise | test | test | 3 | 5 | 8 |
| B04 | The message is measured before it is sent | compiler | compiler | test | 0 | 0 | 12 |
| B05 | Teleportation without an `H` | promise | test | test | 1 | 11 | 12 |
| B06 | `H` where an `X` belongs | promise | test | test | 1 | 4 | 8 |
| B07 | One `CNOT` too many | promise | test | test | 1 | 4 | 8 |
| B08 | Rotation about the wrong axis | promise | test | test | 1 | 2 | 7 |
| B09 | Control and target swapped | promise | test | test | 6 | 13 | 9 |
| B10 | Start state on the wrong qubit | promise | test | test | 1 | 9 | 8 |
| B11 | Scratch qubits undone in the wrong order | promise | test | simulator | 1 | 4 | 0 |
| B12 | `RX(pi/2)` used in a Toffoli | promise | test | test | 8 | 15 | 6 |
| B13 | `CRZ` used instead of `CP` | promise | test | test | 10 | 10 | 10 |
| B14 | Two QFT angles swapped | promise | test | test | 1 | 2 | 7 |
| B15 | Corrections that never run | promise | test | test | 1 | 9 | 10 |
| B16 | The state is measured before it is used | compiler | compiler | test | 0 | 0 | 8 |
| B17 | A classical `if` on a qubit | compiler | compiler | compiler | 0 | 0 | 0 |
| B18 | The Grover oracle marks two answers | promise | test | test | 1 | 2 | 8 |
| B19 | W state with uneven weights | promise | test | test | 1 | 11 | 8 |
| B20 | Wrong inverse QFT | promise | test | test | 1 | 2 | 7 |
| | **Caught, and test lines** | **19** | **20** | **20** | **38** | **103** | **136** |

The sources of the bugs are in [`BUGS.md`](BUGS.md). The full output is in [`results/`](results).

### When the bugs were caught

| | QCLang | Guppy | Q# |
|---|---:|---:|---:|
| Compile time, without a test | 4 | 5 | 1 |
| Compile time, by a promise | 15 | – | – |
| Run time, without a test | 0 | 0 | 3 |
| Run time, by a test | 0 | 15 | 16 |
| **All at compile time** | **19** | **5** | **1** |

QCLang can check a promise at compile time because the compiler simulates the function. That works up to 20 qubits. For anything larger it gives a warning and does not check the promise.

## Test lines

| | QCLang | Guppy | Q# |
|---|---:|---:|---:|
| **All test lines** (this counts for the pass mark) | **38** | **103** | **136** |
| Without lone braces, imports and decorators | 35 | 93 | 78 |

The second row removes the lines that Guppy and Q# need around every test. QCLang is still under half of both, but only just for Q#: 35 lines, where half would be 39.

Bug by bug, QCLang needs

* fewer lines than Guppy for 14 bugs, and the same number for 6;
* fewer lines than Q# for 14 bugs, the same number for 4, and more for 2.

[`count_lines.py`](count_lines.py) counts all three languages in the same way. The programs themselves are not part of the count.

## How clear the errors are

| | QCLang | Guppy | Q# |
|---|---|---|---|
| Errors without a test | Show the lines involved, except for B01, where there is no error | Show the lines involved | Clear for B01, B11 and B17. For B02, a call stack leads to the line |
| Errors from a promise or test | All 15 show the expected and the actual result | All 15 show values from the run. For 5 of them they come after an undo step, so they do not show the wrong result directly | All 16 show only the message that the tester wrote |
| Hints | In every error, but wrong for B12 | Only for B01 | None |

This is what each language says about B07, one `CNOT` too many:

```text
QCLang    = expected: 000: 50%, 111: 50%
          = actual:   000: 50%, 110: 50%

Guppy     AssertionError: assert {'000', '110'} == {'000', '111'}

Q#        program failed: not a GHZ state
```

No language points to the wrong gate when a promise or test fails. Notes for every bug are in [`ERRORS.md`](ERRORS.md).

## Where QCLang loses

### B01: a dropped qubit

```rust
fn apply_hadamard() {
    qubit q = |0>;
    H(q);
    // bug: q is still in superposition here
}
```

QCLang accepts this without a warning. Guppy refuses to compile it, and Q# stops when the program runs.

This is not a fault in the checker. QCLang's types let a qubit be used at most once, and [the documentation](../../docs/language/affine-ownership.md#what-is-not-enforced) says that it may be left unmeasured. The contest shows that this rule is too weak: a real bug gets through that both rivals stop. A promise does not help either. No promise that was tried rejects the buggy version and accepts the fixed one.

### Longer programs

| | QCLang | Guppy | Q# |
|---|---:|---:|---:|
| Lines of the 20 fixed programs, without tests | 671 | 565 | 377 |

QCLang has no Toffoli gate and no controlled rotations or phases. Eleven programs have to build them from `CNOT` and one-qubit gates. A register also needs a new name after every function call that uses it.

Programs and tests together are 709 lines in QCLang, 668 in Guppy and 513 in Q#. **For these 20 bugs, the shorter tests do not make up for the longer programs.**

### Workarounds in B03 and B15

* **B03:** QCLang has no `reset`. The buggy version leaves the entangled scratch qubits behind and takes new ones. The effect is the same, but it needs 15 qubits instead of 8.
* **B15:** an `if` can test one measured bit, but not a whole register. The buggy version tests a bit that is never set, instead of comparing the register with 1.

### The misleading hint in B12

The error is right: it shows `-i|111>` where `|111>` is expected. The hint then says that only the global phase is different, and to leave out `exactly` if the function is never used in a controlled gate. But the extra `-i` appears for two of the eight inputs only, so it is a relative phase and a real bug. **A user who follows the hint hides the bug.**

### More lines than Q#

* **B11:** Q# needs no test, because it checks that scratch qubits are `0` when they are released. QCLang needs one line.
* **B12:** Q# compares the whole operation with a Toffoli in 6 lines. QCLang lists all eight inputs in 8 lines.

### Smaller points

* The error for B03 and B11 shows only 8 of 16 outcomes, so some of the wrong ones are missing.
* A promise error shows the line of the promise, not the line of the mistake.

## Where QCLang ties

* **B02 and B17:** all three languages stop the bug without a test.
* **B04 and B16:** Guppy's compiler stops the bug as well, also without a test.
* **B13:** all three languages need 10 lines.

## What happens next

The plan for this stage had a rule for a failed contest: if the other languages already catch the same bugs, turn `expect` into a checker for Qiskit code instead of continuing with a new language. They caught all 20, so the rule applies.

**The project will not follow that rule and continues with QCLang.** This was decided after the results were known. The reasons are:

* `expect` did what it was made for. It caught all 15 bugs that needed a promise, with 38 lines against 103 and 136, and always at compile time.
* The miss has one specific cause. The ownership checker lets a program drop a qubit without saying so, and that can be changed. [The roadmap](../../docs/development/ROADMAP.md) already lists qubits that must be measured or discarded explicitly.

The compiler was not changed during the contest. B01 will be addressed afterwards.

**A later fix does not change this result.** It stays at 19 of 20 for commit `e05a93f`. These 20 bugs are now known, so running them again after a fix shows that the fix works, but it is not a new contest.

## How the contest was run

1. The 20 bugs, the rules and the pass mark were committed before any code was written for them (`3e0517c`).
2. Each bug was written in a fixed and a buggy version in all three languages, 120 programs in total. All tests were committed before the first run (`3335ba9`).
3. [`check_programs.py`](check_programs.py) checked, without using any test, that all 120 programs behave as `BUGS.md` says.
4. Every test ran on both versions. It had to pass on the fixed one and fail on the buggy one. The Guppy and Q# tests ran 10 times each, always with the same outcome.
5. No test was changed after its first run. Changes to the scripts are listed in [`CHANGES.md`](CHANGES.md).

### Versions

| Tool | Version |
|---|---|
| QCLang | 0.2.2, commit `e05a93f`, built with Rust 1.99.1 |
| Guppy | `guppylang` 1.3.0 with the `selene-sim` 0.3.8 emulator |
| Q# | `qdk` 1.35.0 |
| Tests in Python | `pytest` 9.2.0, `numpy` 2.5.5, Python 3.12.4 |
| System | Windows 11 |

All other Python packages are in [`requirements-lock.txt`](requirements-lock.txt).

## Run it yourself

```bash
python benchmarks/stage3/reproduce.py
```

It needs Git, Rust and Python 3.12 or newer, and about 2 GB of disk space. It builds the compiler from commit `e05a93f`, installs the exact versions of Guppy and Q#, runs all 20 bugs in all three languages, and compares the outcome with the published results. It takes about 15 minutes.

This was tested from fresh clones on two systems. Both gave the same outcome and the same test lines for every bug:

| System | Rust | Python |
|---|---|---|
| Windows 11 | 1.99.1 | 3.12.4 |
| Ubuntu 24.04 | 1.99.0-nightly | 3.12.16 |

The counts in Guppy's error messages differ a little from run to run, because its emulator picks measurement results at random.

## What to keep in mind

* The QCLang project chose the bugs and wrote the programs and tests in all three languages. Someone who works with Guppy or Q# every day might write shorter tests.
* 20 bugs are a small sample. Four of them come from Q# users and none from Guppy users.
* All programs are small. The largest one in the contest needs 15 qubits.
* More points about the choice of bugs are in [`BUGS.md`](BUGS.md#known-weak-points).
