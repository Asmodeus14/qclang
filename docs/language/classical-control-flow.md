# Classical control flow

QCLang emits a flat list of OpenQASM 3 gate and measurement instructions, with no loops or branches. It **evaluates classical code at compile time** while it lowers `main` (`compiler/src/qir/builder.rs`), and emits only the resulting circuit.

## What is evaluated

* `int`, `float` and `bool` arithmetic, comparisons and logic on known values, including variables updated with `=`, `+=`, `-=`, `*=`, `/=`.
* Rotation angles: `RY(2.0 * theta, q)` is emitted with the computed number.
* Register indices: `q[i + 1]`.

Integer overflow and division by zero are compile-time errors.

## Loops are unrolled

```rust
qreg q[3] = |000>;
for i in range(0, 2) { CNOT(q[i], q[i + 1]); }
// cx q[0], q[1];
// cx q[1], q[2];
```

* `for`/`qfor ... in range(start, end[, step])`: the bounds must be compile-time integers. `step` may be negative and must not be zero.
* `while (cond)`: unrolled while the condition is a known `true`.
* `break`, `continue` and `return` are honoured during unrolling. Nothing after a `return` in `main` is emitted.
* At most **100,000** loop iterations are unrolled per program, so an infinite loop is reported instead of hanging.

## `if` with a known condition

Only the branch that is taken is lowered:

```rust
for i in range(0, 4) {
    if (i / 2 * 2 == i) { X(q[i]); }   // x q[0]; x q[2];
}
```

## Conditions that depend on measurements

A measurement result is only known when the circuit runs. QCLang treats such values as *run-time* values:

| Situation | Result |
|---|---|
| Branch or loop on a run-time value whose body has **no quantum operations** (e.g. computing a return value) | Accepted with a warning: it does not appear in the QASM. Variables assigned inside become run-time values. |
| Branch or loop on a run-time value whose body **has** quantum operations (feed-forward, e.g. teleportation corrections) | **Error**: not supported by the OpenQASM 3 backend yet |
| A quantum operation after a run-time branch that may `return`/`break` | **Error**: the operation would be conditional |
| A run-time value used as a loop bound, index or angle | **Error**: must be a compile-time constant |

```rust
let a: cbit = measure(q[0]);
let b: cbit = measure(q[1]);
if (a == b) { return 1; }      // warning only
return 0;
```

OpenQASM 3 can express feed-forward directly (`if (c[0] == true) { x q[1]; }`), but QCLang does not emit it yet. Supporting it is planned; see [NEXT_STEPS](../development/NEXT_STEPS.md).

## `qif` and `qfor`

* `qfor` is accepted and currently behaves **exactly like `for`** (classical unrolling).
* `qif`/`qelse` are parsed and type-checked, but lowering them is an error. Use controlled gates (`CNOT`) instead.

## Functions

The output contains only `main`. Each call to another function is replaced by that function's body:

```rust
fn turn(q: qubit, angle: float) -> qubit {
    RY(angle, q);
    return q;
}

fn main() -> int {
    qubit a = |0>;
    let b: qubit = turn(a, 0.6);   // ry(0.6) q[0];
    let c: qubit = turn(b, 0.5);   // ry(0.5) q[0];
    return 0;
}
```

* A function sees only its parameters and its own variables. Every call gets new ones, including new qubits and classical bits.
* Arguments can be classical values, qubits, whole registers (`qreg[n]`), tuples or structs. Quantum arguments are moved; see [Affine ownership](affine-ownership.md).
* `c[i] = read(q[i]);` stores a measurement made inside `read` in `c[i]`.
* **Recursion is an error**, directly or through other functions, even if a condition would end it. Use a loop.
* If a `return` depends on a measurement result, the returned value is only known at run time. Returning a qubit that way is an error.
* A function cannot have the name of a gate, in upper or lower case, or `measure`.
* A program can make at most 100,000 calls, nested up to 64 deep.
