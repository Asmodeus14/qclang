# QCLang Language Specification

The language documentation has moved to **[docs/language/](docs/language/syntax.md)**:

- [Syntax](docs/language/syntax.md): lexical elements, declarations, expressions, statements
- [Type system](docs/language/type-system.md): types, conversions and the checks performed
- [Affine ownership](docs/language/affine-ownership.md): no cloning, measurement consumes, branches and loops
- [Classical control flow](docs/language/classical-control-flow.md): compile-time evaluation and what the backend rejects
- [Quantum operations](docs/language/quantum-operations.md): qubits, registers, gates and measurement

This file previously described a "v0.6.0" specification. Several of its examples did not work as documented. For example, `RX(3.14, q0)` compiled to `rx(0)`, and returning a qubit from a function had no effect on the generated circuit. The pages above describe what QCLang 0.2.2 actually accepts and compiles.
