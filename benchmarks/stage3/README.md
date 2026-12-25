# Stage 3: the bug contest

20 real bugs, each written in QCLang, Guppy and Q#. The bugs and the rules are in [`BUGS.md`](BUGS.md), which was fixed before any of this code was written.

| File | What it is |
|---|---|
| `bugs/B01` to `bugs/B20` | A fixed and a buggy version in each language: `.qc` is QCLang, `.py` is Guppy, `.qs` is Q# |
| `run.py` | Runs everything and prints the scoreboard |
| `count_lines.py` | Counts the test lines, in the same way for all three languages |
| `check_programs.py` | Checks that the programs behave as `BUGS.md` says, without using any test |
| `results/` | The scoreboard, all results as JSON, and the exact error for every buggy version |
| `ERRORS.md` | How clear each error is, and where QCLang needed a workaround |
| `CHANGES.md` | Every change to a test or a program after the first run |

## How to run it

It needs the compiler and Python 3.12 with the packages in `requirements.txt`.

```bash
cd compiler && cargo build --release && cd ../benchmarks/stage3
python -m pip install -r requirements.txt
python count_lines.py
python check_programs.py
python run.py
```

## How the programs were written

* The buggy version differs from the fixed one only by the mistake, which is marked with `bug:`.
* Each program has a `main` that shows the result. It is part of the program in every language, not of the test.
* Gates that a language does not have are built from the ones it has. QCLang has no Toffoli and no controlled rotations, and Guppy has no controlled phase gate.

## How the tests were written

* The lines between `test:begin` and `test:end` are the test. They are the same in both versions.
* All tests were written from the intended behaviour in `BUGS.md` and committed before the first run.
* Every language gets the shortest test that a skilled user of it would write, with one statement per line.
    * QCLang: a promise. A function that only the promise needs is counted as well.
    * Guppy: runs on the emulator that count outcomes, or `state_output` if only the state shows the mistake. If the program already prints the result, the test uses its `main`.
    * Q#: an operation with `@Test()` that uses `CheckOperationsAreEqual`, or undoes the wanted state and calls `CheckAllZero`. If the program measures the result, the test calls `Main`.
* If something in the program is random, the test repeats it.
* If the compiler or the simulator stops the buggy program without a test, no test is written, and the bug costs 0 lines.
