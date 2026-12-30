# Compilation pipeline

| # | Phase | Code | Input → output | Shown as |
|---|---|---|---|---|
| | Project | `project::Project::around` | `qclang.toml` → the root folder of the imports | `error[project]` |
| 1 | Lexing | `lexer::lex` | text → tokens (line, column) | `error[syntax]` |
| 2 | Parsing | `parser::Parser::parse_program` | tokens → `ast::Program` | `error[syntax]` |
| | Modules | `modules::load`, `Graph::link` | one `ast::Program` per file → one for all | `error[import]` |
| 3 | Semantic analysis | `semantics::SemanticAnalyzer` | AST → typed AST (checked) | `error[semantic]` |
| 4 | Ownership check | `semantics::OwnershipChecker` | AST → checked | `error[ownership]` |
| 5 | Lowering | `qir::builder::QirBuilder` | AST → `QirModule` (main only) | `error[circuit]` |
| 6 | Verification | `qir::analysis::QirAnalyzer` | IR → checked | `error[ownership]` |
| 7 | Promise check | `promise::check_program` | AST → one simulated circuit per promise | `error[promise]` |
| 8 | Optimization (`-O`) | `qir::optimizer::QirOptimizer` | IR → IR, then re-verified | `error[internal]` |
| 9 | Emission | `codegen::QASMGenerator` | IR → OpenQASM 3 + stats | `error[internal]` |

Each phase runs only if the previous phases succeeded. Programs with [several files](#modules) go through phases 1 to 4 file by file.

## Diagnostics

Every phase reports problems as a `Diagnostic` (`src/diagnostic.rs`): a phase, a message, the place in the source, a hint, and optionally other places and an expected and actual result. A hint is required, so no error can be written without one. `Diagnostic::render` shows it with its source lines:

```text
error[ownership]: qubit 'q' used after measurement
 --> hello.qc:5:7
  |
4 |     let r: cbit = measure(q);
  |                           - measured here
5 |     X(q);
  |       ^
  |
  = hint: measurement consumes the qubit. Do this before measuring, or use a new qubit
```

`error[internal]` means that the compiler is wrong, not the program.

`Compiler::build` returns diagnostics. `Compiler::compile_with_stats` returns the same problems as plain text, such as `Semantic error at line 5:7: Qubit 'q' used after measurement (measured at line 4)`.

## 1. Lexing

`lex()` scans with `logos` and tracks lines incrementally, so positions are exact (columns count characters, not bytes). Unknown characters, integers that overflow `i64`, and unterminated strings are errors, and lexing continues so that all of them are reported.

## 2. Parsing

Recursive descent with one token of lookahead (plus a speculative type parse for `(`-prefixed declarations). The parser recovers at statement and item boundaries. Unsupported-but-recognised syntax (tuple destructuring) is reported explicitly rather than ignored.

## Modules

`load` starts at the program, lexes and parses it, and goes on with each file that it imports. The result is a graph in which every file is there once, and each file comes after those that it imports.

* **Finding files.** The rules for a path (`/`, `.qc`, no absolute path) and the library need no disk and are the same everywhere. `disk::Folder` then compares each part of the path with the names in that folder, resolves symbolic links, and refuses a place outside the root folder. That is the folder of the program, or the one of its [`qclang.toml`](../language/modules.md#projects-with-several-folders). On Windows, it removes the prefix `\\?\` first, so that one file has one path.
* **`qclang.toml`** is looked for on the disk before the program is compiled, and only by the command line. The WebAssembly build has neither the search nor a parser for TOML.
* **Names.** Semantic analysis and the ownership check run for each file with its own functions, and with the public ones of the files that it imports. Then every function gets a name that is unique in the program, and all files become one `ast::Program`. Messages show the names as they are in the source.
* **Places.** Each `Span` knows its file. An error in an imported file ends with a note about where it was imported.

See [Modules](../language/modules.md) for the rules of the language.

## 3. Semantic analysis

Two passes. The first collects aliases, structs and **all** function signatures, so calls may precede definitions. The second checks each function body, and the form of its promises: the number of digits, the percentages adding up to 100%, or the functions that `same as` compares. See [Type system](../language/type-system.md).

## 4. Ownership check

Tracks moved and measured *resource paths* (`q`, `q[2]`, `s.field`) through statements, joins the branches that reach the following code, and rejects consumption of outer values inside loops. `inout` parameters have to be there at every end of the function, and no call may get one of their qubits twice. See [Affine ownership](../language/affine-ownership.md).

## 5. Lowering

The builder walks `main` with a scoped environment of compile-time values (`int`, `float`, `bool`, `string`, qubit ids, cbit slots, arrays, tuples, structs, and a *run-time* marker). It:

* allocates qubits and cbits with explicit ids;
* folds expressions and evaluates angles and indices. The right side of `&&` and `||` is skipped if the left side is known and decides the result;
* unrolls loops (100,000-iteration budget) and lowers only taken branches;
* replaces each user function call with the function's body, using a new scope and new qubits (100,000 calls at most, nested up to 64 deep, and `MAX_CALL_NESTING` limits the code around them);
* marks qubits as moved when they get another owner, so a later use through any index is an error. Arguments for `inout` parameters do not move, but no call may get one of their qubits twice;
* lowers both branches of an `if` on a measured bit from the same starting state, then joins them: a qubit consumed in either branch is gone, and a classical value that differs becomes a *run-time* value;
* rejects `qif` and quantum operations under any other run-time control, such as the right side of `&&` after a measured left side. `Effects` in the builder finds everything that a loop on a measurement could do, in its body, in all conditions and in the functions it calls;
* emits warnings for classical-only code that depends on measurements.

See [Classical control flow](../language/classical-control-flow.md).

## 6. Verification

Checks block structure (terminators, nothing after a terminator) and linearity on the ordered op stream: allocation before use, no use after measurement, no double measurement, distinct operands, correct arity, and measurement targets that are allocated cbits. The branches of an `if` are checked separately; a qubit measured in either one counts as measured afterwards.

## 7. Promise check

Checks every `given ... expect ...`, also for functions that `main` never calls. For each promise the builder lowers a circuit that prepares the input and runs only that function. The circuit is verified like `main` and then simulated exactly (`statevector.rs`). For `given any` and `same as`, each input is half of an entangled pair, and the resulting states are compared as density matrices.

This runs before the optimizer, which removes gates on qubits that are never measured. The circuits are thrown away afterwards, so promises do not change the output. A promise that is too large to simulate is a warning. See [Promises](../language/promises.md).

## 8. Optimization

Optional. Two passes are iterated to a fixed point, then the result is verified again. See [Optimization](optimization.md).

## 9. Emission

Translates the single block of `main` to OpenQASM 3 and computes statistics. See [Code generation](code-generation.md).

## Worked example

![bell.qc through the pipeline](../assets/ir-lowering.svg)
