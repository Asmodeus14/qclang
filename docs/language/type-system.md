# Type system

QCLang is statically typed. Every `let` names its type, and `compiler/src/semantics/analyzer.rs` checks every expression before any code is generated.

## Types

| Type | Kind | Notes |
|---|---|---|
| `int` | classical | 64-bit signed |
| `float` | classical | 64-bit IEEE |
| `bool` | classical | `true` / `false` |
| `string` | classical | no operations other than `==` / `!=` |
| `cbit` | classical | a classical bit, usually a measurement result |
| `qubit` | **quantum** | affine: see [Affine ownership](affine-ownership.md) |
| `qreg[n]` | **quantum** | a fixed-size register; indexing yields `qubit` |
| `T name[n]` | classical array | element types `cbit int float bool string` |
| `(T1, T2, ...)` | tuple | quantum if any element is quantum |
| `struct S { ... }` | named | quantum if any field is quantum |
| `type A = T;` | alias | resolved structurally |
| `()` | unit | return type of procedures; `-> ()` can be left out |

A tuple or struct that contains a qubit is itself a quantum value and follows the affine rules.

## Conversions and compatibility

Assignment, initialisation, arguments and returns require the value's type to be compatible with the target:

* identical types are compatible;
* `int` widens to `float`;
* `int` is accepted where a `cbit` is expected (e.g. `cbit c = 0;`), and `cbit` can be compared with `int` (`m == 1`);
* tuples are compatible element-wise.

There are no other implicit conversions. `let i: int = 1.5;` is an error.

## Operators

| Operator | Operands | Result |
|---|---|---|
| `+ - * /` | int/float (mixed → float) | int or float |
| `== !=` | any compatible pair except qubits | bool |
| `< > <= >=` | int/float | bool |
| `&& \|\| & \|` | bool | bool |
| unary `-` | int/float | same |
| unary `!` | bool | bool |

`&&` and `||` come with the first version after 0.4.1. Qubits cannot be compared; measure them first. A `cbit` is not a `bool`: write `r == 1 && flag`.

## Checks performed

* Every name is declared before use, and redeclaring in the same scope is an error. Shadowing in an inner block is allowed.
* Assignments target `mut` variables or elements of `mut` arrays. Quantum values can never be reassigned.
* `if`/`while` conditions are `bool`, and `range()` bounds are `int`.
* Function calls: the function exists (it may be defined later in the file), the argument count matches, and each argument type is compatible with its parameter. A function must not lead back to itself.
* `inout` parameters are `qubit`s or registers, and their arguments are variables, elements of a register or fields of a struct.
* A `cbit` can only start as `0` or receive a measurement result. OpenQASM 3 output has no way to copy another `cbit` or a number into it.
* Arrays have no initializer; assign their elements one by one.
* Return statements match the declared return type, and a non-`()` function returns on every path.
* Gate operands are `qubit`s (or a `qreg` for single-qubit gates), with the right count. Rotation angles are `int` or `float`.
* `measure` takes exactly one `qubit`.
* Constant register indices are within bounds.
* Struct literals list every field exactly once, with compatible types.

Errors carry `line:column` and, where useful, a hint:

![A type error reported by qclang check](../assets/cli-semantic-error.svg)

## Not (yet) in the type system

* Generics, traits and higher-order functions.
* Arrays of qubits other than `qreg`.
* References and lifetimes. A function can only borrow a qubit for one call, with [`inout`](affine-ownership.md#10-inout-qubits-come-back).

See the [roadmap](../development/ROADMAP.md) for the planned extensions.
