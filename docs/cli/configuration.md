# CLI configuration

QCLang has **no configuration file**. Behaviour is controlled by command-line flags and a few environment variables.

## Colour

| Mechanism | Effect |
|---|---|
| `--no-color` | Disable colour for this invocation |
| `CLICOLOR_FORCE=1` | Force colour even when output is not a terminal (highest priority; used by `script/docs/capture_cli.py`) |
| `NO_COLOR` (any value) | Disable colour unless `CLICOLOR_FORCE` is set |
| `CLICOLOR=0` | Disable colour |

Without any of these, colour is used only when stdout is a terminal. Precedence is implemented by the `colored` crate.

Progress bars are drawn only when stderr is a terminal.

## Output streams

* **stdout:** informational lines, generated code (`--show`), statistics, test tables.
* **stderr:** errors (`[ERR]`), warnings (`[WARN]`), and the failure summary.

This means `qclang compile x.qc --show --silent > out.txt` captures only the code listing.

## Exit status

| Code | Meaning |
|---|---|
| 0 | Success (warnings do not affect the status) |
| 1 | At least one input failed to read, compile, check, write, simulate or test; or `update` failed |
| 2 | Command-line usage error (unknown flag or subcommand) |

## Files written

| Command | Files |
|---|---|
| `compile` | `<name>.qasm` / `<name>.json` / `<name>.qir.txt` depending on `-f`, next to the input or in `-o DIR` |
| `run` | `<input>.qasm` next to the input |
| `test --report` | `test_report.json` in the current directory |

`*.qir.txt` and `test_report.json` are listed in `.gitignore`.
