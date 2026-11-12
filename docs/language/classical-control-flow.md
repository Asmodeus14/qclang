# Classical control flow

OpenQASM 2.0 describes a flat list of gate and measurement instructions; it has no loops and no general branching. QCLang therefore **evaluates classical code at compile time** while it lowers `main` (`compiler/src/qir/builder.rs`), and emits only the resulting circuit.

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
| Branch or loop on a run-time value whose body **has** quantum operations (feed-forward, e.g. teleportation corrections) | **Error**: not supported by the OpenQASM 2.0 backend yet |
| A quantum operation after a run-time branch that may `return`/`break` | **Error**: the operation would be conditional |
| A run-time value used as a loop bound, index or angle | **Error**: must be a compile-time constant |

```rust
let a: cbit = measure(q[0]);
let b: cbit = measure(q[1]);
if (a == b) { return 1; }      // warning only
return 0;
```

OpenQASM 2.0 can express a restricted form of feed-forward (`if (creg == n) gate;`). Supporting it is planned; see [NEXT_STEPS](../development/NEXT_STEPS.md).

## `qif` and `qfor`

* `qfor` is accepted and currently behaves **exactly like `for`** (classical unrolling).
* `qif`/`qelse` are parsed and type-checked, but lowering them is an error. A quantum-controlled branch has no direct OpenQASM 2.0 form. Use controlled gates (`CNOT`) instead.

## Functions

Only `main` is lowered. Other functions are parsed and fully type- and ownership-checked, but **calling a user-defined function from `main` is an error** until inlining is implemented.
