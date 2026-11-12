# QCLang Command Line Interface

The CLI reference has moved to **[docs/cli/commands.md](docs/cli/commands.md)**. Environment variables, exit codes and output streams are covered in [docs/cli/configuration.md](docs/cli/configuration.md).

Quick reference:

```bash
qclang compile <files...> [-o DIR] [-f qasm|json|both|qir] [--show] [-O]
qclang check   <files...> [--ast]
qclang run     <file> [--simulate] [--no-opt]
qclang test    [DIR] [-p PATTERN] [--report]
qclang capabilities | info | version | benchmark [-i N] | repl
qclang update  [--latest | --tag TAG] [--force]
```

Exit status: `0` success, `1` failure, `2` usage error.
