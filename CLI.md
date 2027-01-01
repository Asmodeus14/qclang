# QCLang Command Line Interface

The CLI reference has moved to **[docs/cli/commands.md](docs/cli/commands.md)**. Environment variables, exit codes and output streams are covered in [docs/cli/configuration.md](docs/cli/configuration.md).

Quick reference:

```bash
qclang compile <files...> [-o DIR] [-f qasm|json|both|qir] [--show] [-O]
qclang check   <files...> [--ast]
qclang run     <file> [--provider local|qiskit-sim|ibm-fake|ibm] [--shots N] [--simulate] [--no-opt]
qclang test    [DIR] [-p PATTERN] [--report]
qclang new     <path> [--name NAME]                                 # a new project
qclang build   [-O] [--fail-on-unchecked]                           # the project of the current folder
qclang providers | backends [--provider P] | job <id>
qclang capabilities | info | version | benchmark [-i N] | repl
qclang update  [--latest | --tag TAG] [--yes] [--force]
```

Exit status: `0` success, `1` failure, `2` usage error, `101` the compiler crashed (please [report it](https://github.com/Asmodeus14/qclang/issues/new/choose)).
