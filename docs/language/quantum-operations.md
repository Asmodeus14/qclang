# Quantum operations

## Allocation

```rust
qubit a = |0>;           // one qubit in |0>
qubit b = |1>;           // one qubit in |1> (emitted as x after allocation)
qreg r[4] = |0101>;      // four qubits; bit i of the ket initialises r[i]
```

All qubits start in |0⟩ in OpenQASM. A `1` in the ket is prepared with an `x` gate at the point of allocation. Qubits are numbered in allocation order into one register `q`.

## Gates

| QCLang | Qubits | OpenQASM 2.0 (`qelib1.inc`) | Matrix / meaning |
|---|---|---|---|
| `H(q)` | 1 | `h` | Hadamard |
| `X(q)` `Y(q)` `Z(q)` | 1 | `x` `y` `z` | Pauli |
| `S(q)` | 1 | `s` | diag(1, i) |
| `T(q)` | 1 | `t` | diag(1, e^{iπ/4}) |
| `RX(θ, q)` `RY(θ, q)` `RZ(θ, q)` | 1 | `rx(θ)` `ry(θ)` `rz(θ)` | rotations; θ in radians, evaluated at compile time |
| `CNOT(c, t)` | 2 | `cx` | controlled-X |
| `SWAP(a, b)` | 2 | three `cx` | `qelib1.inc` has no `swap` |

* Gate names are case-insensitive.
* A gate statement acts **in place**. `H(q);` changes `q` and does not create a new qubit.
* A single-qubit gate applied to a whole `qreg` is applied to every element: `H(r);` emits `h r[0]; h r[1]; ...`.
* Multi-qubit gates need distinct qubits ([affine rule 2](affine-ownership.md#2-gates-borrow-in-place)).
* There is no `PI` constant yet. Write the number, or compute it from a `let`.

Not available yet: `Sdg`/`Tdg`, `CZ`, Toffoli (`ccx`), `U`, user-defined gates. These are planned; see [NEXT_STEPS](../development/NEXT_STEPS.md).

## Measurement

```rust
let r: cbit = measure(q);         // measure into a fresh classical bit
mut cbit c[3];
c[2] = measure(q2);               // measure into a specific slot
```

* `measure` takes exactly one qubit and consumes it ([affine rule 3](affine-ownership.md#3-measurement-consumes)).
* Classical bits are numbered in allocation order into one register `c`. A `cbit` array allocates its bits when it is declared.
* To measure a register, loop over it: `for i in range(0, n) { c[i] = measure(q[i]); }`.

## Example

```rust
fn main() -> int {
    qreg q[3] = |000>;
    H(q[0]);
    for i in range(0, 2) { CNOT(q[i], q[i + 1]); }
    mut cbit c[3];
    for i in range(0, 3) { c[i] = measure(q[i]); }
    return 0;
}
```

This is [`examples/ghz.qc`](../../examples/ghz.qc). It compiles to the 3-qubit GHZ circuit `h q[0]; cx q[0], q[1]; cx q[1], q[2];` followed by three measurements.
