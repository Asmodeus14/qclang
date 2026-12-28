# Your first quantum program: a Bell pair

This walkthrough builds [`examples/bell.qc`](../../examples/bell.qc), explains what the compiler does with each line, and then breaks the program on purpose to show the affine checks.

## The program

```rust
fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;

    H(a);        // a -> (|0> + |1>) / sqrt(2)
    CNOT(a, b);  // entangle: (|00> + |11>) / sqrt(2)

    let ra: cbit = measure(a);   // measurement consumes `a`
    let rb: cbit = measure(b);   // ... and `b`

    return 0;
}
```

| Statement | Meaning |
|---|---|
| `qubit a = \|0>;` | Allocate a fresh qubit in state \|0⟩. (`\|1>` is prepared with an `x` gate.) |
| `H(a);` | Apply a Hadamard **in place**. Gates do not create new qubits. |
| `CNOT(a, b);` | Controlled-NOT, control `a`, target `b`. |
| `let ra: cbit = measure(a);` | Measure `a` into a new classical bit. After this, `a` can no longer be used. |
| `return 0;` | `main` must return its declared type. The value is *not* part of the circuit. |

## Compile

```bash
qclang compile examples/bell.qc --show
```

```qasm
qubit[1] a;
qubit[1] b;
bit[1] ra;
bit[1] rb;

h a[0];
cx a[0], b[0];
ra[0] = measure a[0];
rb[0] = measure b[0];
```

Every variable that creates a qubit or a classical bit becomes a register with its name. See [Registers](../runtime/execution-model.md#registers).

![Bell circuit](../assets/bell-circuit.svg)

How each statement becomes IR and then QASM:

![Lowering of bell.qc](../assets/ir-lowering.svg)

## Simulate (experimental)

```bash
qclang run examples/bell.qc --simulate
```

The built-in statevector simulator prints one sampled shot. Because the qubits are entangled, both measurements always agree (`0,0` or `1,1`).

## Break it on purpose

The comments show the first line of each error.

**Use after measurement**

```rust
let ra: cbit = measure(a);
H(a);   // error: qubit 'a' used after measurement
```

**Cloning**

```rust
let c: qubit = a;   // moves `a` into `c`
CNOT(a, b);         // error: use of moved quantum value 'a'
```

**Same qubit twice**

```rust
CNOT(a, a);         // error: qubit 'a' is passed more than once to gate CNOT
```

**Qubit measured in only one branch**

```rust
let ra: cbit = measure(a);
if (ra == 1) { let rb: cbit = measure(b); }
X(b);               // error: qubit 'b' may have been measured
```

An `if` on a measurement result is fine by itself: `if (ra == 1) { X(b); }` becomes `if (ra[0] == true) { x b[0]; }`. See [Classical control flow](../language/classical-control-flow.md).

![Affine errors from the real compiler](../assets/cli-affine-error.svg)

Continue with [Affine ownership](../language/affine-ownership.md) for the precise rules.
