# Affine ownership

Quantum states cannot be copied (the *no-cloning theorem*), and measurement destroys superposition. QCLang encodes both facts in its type system: **a quantum value may be used at most once as an owned value**. Types with this property are called *affine*.

Two independent passes enforce the rules:

1. `semantics/ownership_checker.rs` runs on the AST and reports errors with source positions.
2. `qir/analysis.rs` (the IR verifier) runs on the fully unrolled circuit, where every operand is a concrete qubit. It re-checks the measurement rules exactly, including uses with computed indices that the first pass cannot resolve.

## The rules

### 1. Binding moves (no cloning)

Binding a quantum value to a new name, passing it to a function, returning it, or putting it in a tuple or struct **moves** it. The old name is unusable afterwards.

```rust
qubit a = |0>;
let b: qubit = a;      // `a` moves into `b`; both names denote the same physical qubit
H(b);                  // ok
H(a);                  // error: Use of moved quantum value 'a' (moved at line 2)
```

A gate used as a value acts in place and moves its first operand:

```rust
let b: qubit = H(a);   // H is applied to a, and a is moved into b
```

### 2. Gates borrow in place

A gate statement such as `H(q);` or `CNOT(a, b);` uses its operands without consuming them. A single gate may not name the same qubit twice, because that has no physical meaning and is invalid OpenQASM:

```rust
CNOT(a, a);            // error: Qubit 'a' is passed more than once to gate CNOT
SWAP(r[1], r[1]);      // error: the same register element twice
```

### 3. Measurement consumes

```rust
let r: cbit = measure(q);
X(q);                  // error: Qubit 'q' used after measurement (measured at line …)
let s: cbit = measure(q); // error: Qubit 'q' is measured twice
```

### 4. Registers are tracked element by element

```rust
qreg q[3] = |000>;
let r: cbit = measure(q[0]);
H(q[1]);               // ok: a different element
H(q);                  // error: the whole register includes the measured q[0]
```

Struct fields are tracked the same way (`measure(node.q)` leaves `node.id` usable).

### 5. Branches join conservatively

Both arms of an `if` start from the same state. Afterwards, a value consumed on *either* path counts as consumed:

```rust
if (flag) { let r: cbit = measure(q); }
X(q);                  // error: Qubit 'q' may have been measured (in a branch at line …)
```

The checker does not evaluate conditions. This holds even when `flag` is a compile-time constant. The same rule applies to an `if` on a measurement result, where the circuit really can take either path.

A branch that returns never reaches the code after it, so what it consumed does not count there:

```rust
fn maybe_flip(q: qubit, flip: bool) -> qubit {
    if (!flip) { return q; }
    X(q);              // ok: this line only runs when `q` was not returned
    return q;
}
```

### 6. Loops may not consume outer values

A loop body runs repeatedly, so consuming a value declared *outside* the loop is an error. Values declared inside the loop are fresh on each iteration:

```rust
qubit q = |0>;
for i in range(0, 3) { let r: cbit = measure(q); }   // error: ... inside a loop

for i in range(0, 3) { qubit t = |0>; let r: cbit = measure(t); }   // ok
```

Indexing a register with the loop variable is the normal way to touch each element once:

```rust
qreg q[3] = |000>;
for i in range(0, 3) { let r: cbit = measure(q[i]); }   // ok
```

### 7. Functions take ownership and can give it back

Passing a qubit to a function moves it. To keep using it, return it:

```rust
fn flip(q: qubit) -> qubit { X(q); return q; }
fn drop_it(q: qubit) -> () { return; }

let b: qubit = flip(a);   // use `b` from now on
drop_it(b);
H(b);                     // error: Use of moved quantum value 'b'
```

Registers work the same way: `let r: qreg[2] = bell(q);`.

### 8. Computed indices are checked after unrolling

`q[i]` with a non-literal `i` cannot be resolved on the AST. Once loops are unrolled, every index is a known number. The compiler then rejects any use of a qubit that has been moved, and the IR verifier rejects any use after measurement:

```rust
for i in range(0, 2) { let a: cbit = measure(q[i]); }
for i in range(0, 2) { let b: cbit = measure(q[i]); }
// error[ownership]: qubit q[0] (q0) is measured more than once
// Both measurements are shown with their source lines.
```

Every IR operation carries the source location it was lowered from, and every qubit remembers its source name (`q[0]`, `a`, `p.x`), so these diagnostics point back at the program.

## What is *not* enforced

* **Linearity.** A qubit may be left unmeasured; affine types allow discarding.
* **Computed indices inside functions that are never called.** They are checked after unrolling, which only happens to code that `main` reaches.

## Real output

![Two affine errors reported by qclang](../assets/cli-affine-error.svg)
