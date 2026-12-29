# CLI configuration

QCLang has **no configuration file**. Behaviour is controlled by command-line flags and a few environment variables.

## Colour

| Mechanism | Effect |
|---|---|
| `--color=always` / `--color=never` | Always or never use colour. Beats everything below |
| `NO_COLOR` (any value that is not empty) | No colour |
| `CLICOLOR_FORCE=1` | Colour even if the output is not a terminal |
| `CLICOLOR=0` | No colour |

Without any of these (`--color=auto`), stdout and stderr are looked at **separately**, and each one is coloured only if it is a terminal. `qclang check x.qc 2> log.txt` never writes colour codes to `log.txt`, even when stdout is a terminal.

`--no-color` still works and means `--color=never`.

## Execution providers

| Variable | Effect |
|---|---|
| `QCLANG_PYTHON` | Python interpreter used for the `qiskit-sim`, `ibm-fake` and `ibm` providers (default: `python3`, or `python` on Windows) |
| `QISKIT_IBM_TOKEN`, `QISKIT_IBM_INSTANCE` | IBM Quantum credentials, read by the Qiskit SDK. Alternatively, save an account once; see [IBM Quantum](../runtime/ibm-quantum.md) |

## Output streams

* **stdout:** results, which are generated code (`--show`), syntax trees, statistics, counts and test tables.
* **stderr:** everything else, which is progress, warnings and errors.

`qclang compile x.qc --show > out.qasm` writes exactly the generated program. With `--quiet`, a successful `check` or `compile` prints nothing at all.

## Exit status

| Code | Meaning |
|---|---|
| 0 | Success. Warnings do not affect the status, with one exception: `check` and `test` have the flag [`--fail-on-unchecked`](commands.md#check) (newer than version 0.3.0) |
| 1 | At least one input failed to read, compile, check, write, run or test, a promise was broken, a promise was not checked and `--fail-on-unchecked` is set, or another operation failed. The reason is on stderr |
| 2 | Wrong usage, such as an unknown flag or subcommand |
| 101 | The compiler crashed. Please report it |

## Files written

| Command | Files |
|---|---|
| `compile` | `<name>.qasm` / `<name>.json` / `<name>.qir.txt` depending on `-f`, next to the input or [in `-o DIR`](commands.md#several-files-in-one-directory) |
| `run` | `<input>.qasm` next to the input; with `--provider`, also `<input>.counts.json` |
| `test --report` | `test_report.json` in the current directory |

`*.qir.txt`, `*.counts.json` and `test_report.json` are listed in `.gitignore`.
