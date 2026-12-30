# Syntax

This page is the reference for QCLang's concrete syntax as accepted by `compiler/src/lexer.rs` and `compiler/src/parser.rs`. Whether a construct can be *compiled* to OpenQASM is a separate question, covered in [Classical control flow](classical-control-flow.md) and the [implementation status](../development/implementation-status.md).

## Lexical elements

| Element | Form | Examples |
|---|---|---|
| Integer | `[0-9]+` (fits in `i64`, otherwise a lexical error) | `0`, `42` |
| Float | `[0-9]+.[0-9]*` | `3.14`, `1.` |
| String | `"..."` (no escape sequences) | `"label"` |
| Boolean | `true`, `false` | |
| Ket | `\|` followed by one or more of `0`/`1`, then `>` | `\|0>`, `\|101>` |
| Identifier | `[a-zA-Z_][a-zA-Z0-9_]*` (ASCII only) | `q`, `result_1` |
| Comments | `// line` and `/* block */` (not nested) | |

`%` is only used in [promises](promises.md). Any other character is a lexical error that names the character and its position.

`::` stands between a [module](modules.md) and its function. `import`, `pub`, `as`, `inout`, `given` and `expect` are special only in their places, and can be used as names.

**Keywords:** `fn let mut return if else while for in range break continue qif qelse qfor type struct tuple int float bool string qubit qreg cbit true false`

## Program structure

A program is a sequence of top-level items: imports, functions, `struct` definitions and `type` aliases. A statement at the top level is a syntax error.

```rust
type Pair = (int, int);

struct Node {
    id: int,
    q: qubit,
};                                   // the trailing `;` is required

fn helper(x: int, mut y: int) -> int {
    return x + y;
}

fn main() -> int {                   // the entry point lowered to OpenQASM
    return 0;
}
```

* Parameters can be written `name: type` or `type name`. A `mut` prefix makes the parameter assignable.
* An `inout` prefix, as in `inout q: qubit`, leaves the qubit or register [with the caller](affine-ownership.md#10-inout-qubits-come-back). The call has no mark: `plus(q[0]);`. `inout` is only special in front of a parameter and can still be used as a name.
* `-> type` can be left out for a function that returns nothing. `-> ()` means the same.
* Imports come first, and `pub` in front of `fn` lets other files call the function. See [Modules](modules.md), which are not in a release yet, only on `master`:

```rust
import std::states;
import "lib/adders.qc" as wide;

pub fn prepare(inout q: qreg[3]) { states::ghz3(q); }
```

* Between the header and the body there can be [promises](promises.md) about what the function does:

```rust
fn bell(a: qubit, b: qubit) -> (qubit, qubit)
    given 00 expect 00: 50%, 11: 50%
{
    H(a);
    CNOT(a, b);
    return (a, b);
}
```

The complete form is `[given INPUT] expect RESULT`:

| Part | Forms |
|---|---|
| `INPUT` | digits (`01`) or a ket (`\|01>`), `any`, then `name = value` for classical parameters, separated by commas |
| `RESULT` | `LABEL: NUMBER%`, separated by commas |
| | `[exactly]` and a state: terms such as `\|01>`, `2\|01>`, `0.6i\|01>` or `(0.5 - 0.5i)\|01>`, joined by `+` and `-` |
| | `[exactly] same as FUNCTION`, or `[exactly] same as input` |

## Declarations

```rust
let x: int = 5;                // immutable binding
let mut total: float = 0.0;    // mutable binding

int n = 3;                     // C-style declaration (immutable)
qubit q = |0>;                 // a single qubit, |0> or |1>
qreg r[3] = |010>;             // a register; the ket length must equal the size
cbit c;                        // a classical bit (initially 0)
cbit bits[4];                  // array of cbit/int/float/bool/string
mut cbit out[3];               // a mutable array, so it can receive measurements
```

Quantum values cannot be declared `mut`. Destructuring (`let (a, b) = ...`) is reported as unsupported.

## Expressions

Precedence, from lowest to highest. All binary operators are left-associative except assignment.

| Level | Operators |
|---|---|
| assignment (right-assoc.) | `=` `+=` `-=` `*=` `/=` |
| logical or, right side only if needed | `\|\|` |
| logical and, right side only if needed | `&&` |
| logical or, always both sides | `\|` |
| logical and, always both sides | `&` |
| equality | `==` `!=` |
| relational | `<` `>` `<=` `>=` |
| additive | `+` `-` |
| multiplicative | `*` `/` |
| unary | `-` `!` |
| postfix | call `f(...)`, index `a[i]`, field `s.f`, tuple element `t.0` |

Blocks, brackets, types and signs can be at most 200 levels deep inside each other, and one expression can have at most 1,000 operators. The compiler reports code beyond that as an error.

`&&`, `||`, `&` and `|` take two `bool` values. [Classical control flow](classical-control-flow.md#-and-) describes when the right side of `&&` and `||` is skipped. There is no `&&=` and no `||=`: write `a = a && b;`. `^`, `++` and `--` are recognised by the lexer but are **not** valid in expressions.

> `&&` and `||` are **not in a release yet.** They work on the `master` branch, and come with the first version after 0.4.1. In 0.4.1, use `&` and `|`.

`&&` and `||` bind less tightly than `&` and `|`, so each side can contain them: `a | b && c` means `(a | b) && c`.

Other forms: tuples `(1, true)`, struct literals `Node { id: 1, q: |0> }`, parentheses for grouping.

**Known limitations**

* Indexing applies to a name: `q[i]` works, `f()[0]` does not.
* Two consecutive tuple indices (`t.0.1`) do not parse, because `0.1` lexes as a float. Bind the inner tuple first.

## Gates and measurement

Calls whose name is a gate are parsed as gate applications. Gate names are case-insensitive (`H` and `h` are the same gate). A function of the program can [replace some of the gates](quantum-operations.md#functions-with-the-name-of-a-gate).

```rust
H(q);  X(q);  Y(q);  Z(q);  S(q);  Sdg(q);  T(q);  Tdg(q);  SX(q);
P(angle, q);  RX(angle, q);  RY(angle, q);  RZ(angle, q);   // the angle comes first
U(theta, phi, lambda, q);                                   // after 0.4.1, not in a release yet
CNOT(control, target);  CY(control, target);  CZ(control, target);  CH(control, target);
CP(angle, control, target);  CRX(angle, control, target);   // also CRY and CRZ
SWAP(a, b);  CCX(control1, control2, target);  CSWAP(control, a, b);
let r: cbit = measure(q);
```

See [Quantum operations](quantum-operations.md).

## Statements and control flow

```rust
if (x > 1) { ... } else if (x == 1) { ... } else { ... }
if flag { ... }                       // parentheses are optional
while (i < 4) { ...; i += 1; }        // while also accepts a bare condition
for i in range(0, 4) { ... }          // end exclusive
for i in range(6, 0, -2) { ... }      // optional step; may be negative
qfor i in range(0, 4) { ... }         // currently identical to `for`
qif (q) { ... } qelse { ... }         // parsed; rejected by the backend
break;  continue;  return;  return expr;
{ ... }                               // a nested block introduces a scope
```

In an unparenthesised condition, `name {` begins the body rather than a struct literal, as in Rust. Inside parentheses, struct literals are allowed.

## Error recovery

The parser reports every syntax error it can find in one run. After an error inside a function it skips to the next statement; after an error in an item it skips to the next `fn`, `struct` or `type`. After an error in an import, the next import is read as well.
