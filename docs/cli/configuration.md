# CLI configuration

QCLang has **no configuration file**. Behaviour is controlled by command-line flags and a few environment variables. [`qclang.toml`](../language/modules.md#projects-with-several-folders) describes a project and has no options.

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
| `QCLANG_PYTHON` | Python interpreter used for the `qiskit-sim`, `ibm-fake` and `ibm` providers. Without it, see [Which Python](#which-python) |
| `QISKIT_IBM_TOKEN` | API key for IBM Quantum. Alternatively, save an account once; see [IBM Quantum](../runtime/ibm-quantum.md) |
| `QISKIT_IBM_INSTANCE` | CRN or name of the instance to use, and so also the plan that pays for the QPU time. It works with `QISKIT_IBM_TOKEN` and with a saved account, where it replaces the saved instance. Without any instance, IBM's SDK chooses one. Up to version 0.5.0, it has no effect with a saved account |

### Which Python

The providers `qiskit-sim`, `ibm-fake` and `ibm`, and the commands `providers`, `backends` and `job`, need a Python with the Qiskit packages. QCLang uses the first one that it finds:

1. `QCLANG_PYTHON`, if it is set.
2. Only on Windows: `python.exe` in the folder of `qclang.exe`. In a virtual environment, it is next to the program from pip.
3. `python` (Windows) or `python3` (Linux and macOS) on the `PATH`.

With pip in a virtual environment, activate the environment, and its Python is used. If you call the program by its full path instead, without activating, the systems differ:

| | Python that is used |
|---|---|
| Windows: `C:\path\to\venv\Scripts\qclang.exe` | the one of the virtual environment |
| Linux, macOS: `/path/to/venv/bin/qclang` | `python3` on the `PATH`, often without Qiskit |

There, activate the environment first, or set `QCLANG_PYTHON=/path/to/venv/bin/python`. `qclang providers` shows which packages are found.

## Output streams

* **stdout:** results, which are generated code (`--show`), syntax trees, statistics, counts and test tables.
* **stderr:** everything else, which is progress, warnings and errors.

`qclang compile x.qc --show > out.qasm` writes exactly the generated program. With `--quiet`, a successful `check` or `compile` prints nothing at all.

## Exit status

| Code | Meaning |
|---|---|
| 0 | Success. Warnings do not affect the status, with one exception: `check`, `test` and `build` have the flag [`--fail-on-unchecked`](commands.md#check) |
| 1 | At least one input failed to read, compile, check, write, run or test, a promise was broken, a promise was not checked and `--fail-on-unchecked` is set, or another operation failed. The reason is on stderr |
| 2 | Wrong usage, such as an unknown flag or subcommand, or an option that has no effect |
| 101 | The compiler crashed. Please report it |

## Files written

| Command | Files |
|---|---|
| `compile` | `<name>.qasm` / `<name>.json` / `<name>.qir.txt` depending on `-f`, next to the input or [in `-o DIR`](commands.md#several-files-in-one-directory) |
| [`new`](commands.md#new) | `qclang.toml`, `src/main.qc` and `.gitignore` in a new or empty folder |
| [`build`](commands.md#build) | `target/<name>.qasm` in the folder of the project. If the build fails, the one of an earlier build is removed |
| `run` | `<input>.qasm` next to the input; with `--provider`, also `<input>.counts.json` |
| `run` with a Qiskit provider, `providers`, `backends`, `job` | a helper script for Python, in a private temporary folder that is removed at the end |
| `test --report` | `test_report.json` in the current directory |
| `update` | replaces the program itself; the download is in a private temporary folder that is removed at the end |

If there is a link with the name of an output, `compile`, `build`, `run` and `test --report` stop with an error and leave it alone. In version 0.5.1 and older, `compile`, `run` and `test --report` replace the file that it leads to.

The folder after `compile -o` cannot be a link either. Name the folder that it leads to. Links further up in the path are fine, as in `-o link/out`. In version 0.5.1 and older, `-o` accepts a link.

`*.qir.txt`, `*.counts.json` and `test_report.json` are listed in `.gitignore`.
