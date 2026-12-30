# Classical control flow

QCLang **evaluates classical code at compile time** while it lowers `main` (`compiler/src/qir/builder.rs`), and emits only the resulting circuit: OpenQASM 3 gates and measurements, plus an `if` where a measurement result decides what happens.

## What is evaluated

* `int`, `float` and `bool` arithmetic, comparisons and logic on known values, including variables updated with `=`, `+=`, `-=`, `*=`, `/=`.
* Rotation angles: `RY(2.0 * theta, q)` is emitted with the computed number.
* Register indices: `q[i + 1]`.

Integer overflow and division by zero are compile-time errors.

## `&&` and `||`

> **Not in a release yet.** These operators work on the `master` branch, and come with the first version after 0.4.1.

`a && b` is true if both sides are, and `a || b` if at least one is. The right side only counts if the left side does not decide the result alone. When the compiler knows that it does, it skips the right side completely:

```rust
let n: int = 0;
if (n != 0 && 10 / n > 1) { X(q[0]); }   // no division by zero

// An `if (r[0] == true)` for q[1] and for q[2], and nothing for 3 and 4.
for i in range(1, 5) {
    if (i < 3 && r == 1) { X(q[i]); }
}
```

| Left side | What happens with the right side |
|---|---|
| Known, and decides the result: `false && ...`, `true \|\| ...` | It is **skipped**: no calculation, no measurement, no gate. Its types and its [use of qubits](affine-ownership.md) are still checked |
| Known, and does not decide: `true && ...`, `false \|\| ...` | It is the result |
| Depends on a measurement: `r == 1 && ...` | It is **calculated now**, because the compiler cannot know which result will come. A division by zero in it is an error |

With a measured left side, the right side works like the body of `if (r == 1)`, with one difference: it has no place in the output for quantum operations. So a gate, a measurement or a new qubit there is an **error**. Do it in a statement of its own, or inside an `if`:

```rust
if (r == 1 && measure(b) == 1) { X(c); }         // error

// Correct: `b` is only measured if `r` is 1.
if (r == 1) { if (measure(b) == 1) { X(c); } }
```

* Both sides have to be `bool`. A measured bit is not one: write `r == 1 && ...`, not `r && ...`.
* `r == 1 && s == 1` with two measured bits follows the [rules for conditions](#conditions-that-depend-on-measurements), like `&`: with quantum operations in the `if`, it is an error. Put one `if` inside another.
* A qubit that the right side consumes cannot be used afterwards, even if the right side is skipped.
* `&` and `|` have not changed: they always calculate both sides, so `n != 0 & 10 / n > 1` is a division by zero if `n` is 0.
* The values in the `given` of a [promise](promises.md#the-input) can use `+ - * /`, but no comparisons and none of these four operators.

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

A measurement result is only known when the circuit runs. An `if` that tests one becomes a real `if` in the output:

```rust
let r: cbit = measure(q[0]);
if (r == 1) {                  // if (r[0] == true) {
    X(q[1]);                   //   x q[1];
} else {                       // } else {
    H(q[1]);                   //   h q[1];
}                              // }
```

* The condition must come down to **one measured bit** being 0 or 1: `r == 1`, `r != 0`, `!(r == 1)`, or a `bool` variable set from one of these. A part that the compiler knows can be added with `&&` or `||`: `i < 3 && r == 1`. To test several bits, put one `if` inside another.
* A branch can contain anything that works outside it, including measurements, function calls and more `if`s.
* A bit that was not measured yet is 0.
* A qubit measured or moved in either branch cannot be used afterwards. See [Affine ownership](affine-ownership.md#5-branches-join-conservatively).
* A classical variable that ends up with a different value in each branch becomes a *run-time* value.

What can be done with run-time values is limited:

| Situation | Result |
|---|---|
| An `if` or loop on a run-time value with **no quantum operations** inside (e.g. computing a return value) | Accepted with a warning: it does not appear in the output. What it assigns, also in a condition, is a run-time value afterwards. |
| Quantum operations in an `if` that tests several bits or a run-time variable | **Error** |
| Quantum operations in a loop that a measurement controls, through its condition, `break` or `continue`. The condition itself counts too: `while (measure(q[i]) == 1)` | **Error**. Use a `for` loop with a fixed range and an `if` in it. |
| A quantum operation after an `if` on a measurement in which one branch returns | **Error**: it would run only for some results. Put it in the other branch. |
| A run-time value used as a loop bound, index or angle | **Error**: must be a compile-time constant |

```rust
let a: cbit = measure(q[0]);
let b: cbit = measure(q[1]);
if (a == b) { return 1; }      // warning only
return 0;
```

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
    let b: qubit = turn(a, 0.6);   // ry(0.6) a[0];
    let c: qubit = turn(b, 0.5);   // ry(0.5) a[0];
    return 0;
}
```

* A function sees only its parameters and its own variables. Every call gets new ones, including new qubits and classical bits.
* Arguments can be classical values, qubits, whole registers (`qreg[n]`), tuples or structs. Quantum arguments are moved, except for [`inout` parameters](affine-ownership.md#10-inout-qubits-come-back); see [Affine ownership](affine-ownership.md). So `turn(q[i], 0.6);` can stand in a loop or a branch if `turn` takes its qubit as `inout`.
* `c[i] = read(q[i]);` stores a measurement made inside `read` in `c[i]`.
* **Recursion is an error**, directly or through other functions, even if a condition would end it. Use a loop.
* A `return` can depend on a measurement result. If the branches return different values, the result is a run-time value. If they return different qubits, that is an error.
* A function cannot have the name of a gate, in upper or lower case, or `measure`.
* A program can make at most 100,000 calls, nested up to 64 deep. A call inside other calls also fails if the statements and expressions around them add up to more than 3,000 levels, or 1,000 in a browser.
