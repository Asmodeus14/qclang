# Quantum operations

## Allocation

```rust
qubit a = |0>;           // one qubit in |0>
qubit b = |1>;           // one qubit in |1> (emitted as x after allocation)
qreg r[4] = |0101>;      // four qubits; bit i of the ket initialises r[i]
```

All qubits start in |0⟩ in OpenQASM. A `1` in the ket is prepared with an `x` gate at the point of allocation. In the output, each variable that creates qubits is a [register](../runtime/execution-model.md#registers) with its name.

## Gates

| QCLang | Qubits | OpenQASM 3 (`stdgates.inc`) | Matrix / meaning |
|---|---|---|---|
| `H(q)` | 1 | `h` | Hadamard |
| `X(q)` `Y(q)` `Z(q)` | 1 | `x` `y` `z` | Pauli |
| `S(q)` | 1 | `s` | diag(1, i) |
| `T(q)` | 1 | `t` | diag(1, e^{iπ/4}) |
| `Sdg(q)` `Tdg(q)` | 1 | `sdg` `tdg` | the inverses of `S` and `T` |
| `SX(q)` | 1 | `sx` | square root of X: `SX(q); SX(q);` is exactly `X(q);` |
| `P(θ, q)` | 1 | `p(θ)` | diag(1, e^{iθ}) |
| `RX(θ, q)` `RY(θ, q)` `RZ(θ, q)` | 1 | `rx(θ)` `ry(θ)` `rz(θ)` | rotations; θ in radians, evaluated at compile time |
| `U(θ, φ, λ, q)` | 1 | `p(λ)`, `ry(θ)`, `p(φ)` | [every gate on one qubit](#u-every-gate-on-one-qubit) |
| `CNOT(c, t)` | 2 | `cx` | controlled-X |
| `CY(c, t)` `CZ(c, t)` `CH(c, t)` | 2 | `cy` `cz` `ch` | controlled Y, Z and Hadamard |
| `CP(θ, c, t)` | 2 | `cp(θ)` | controlled `P`: multiplies \|11⟩ by e^{iθ} |
| `CRX(θ, c, t)` `CRY(θ, c, t)` `CRZ(θ, c, t)` | 2 | `crx(θ)` `cry(θ)` `crz(θ)` | controlled rotations |
| `SWAP(a, b)` | 2 | `swap` | exchanges the two qubits |
| `CCX(c1, c2, t)` | 3 | `ccx` | Toffoli: `X` on `t` if both controls are 1 |
| `CSWAP(c, a, b)` | 3 | `cswap` | Fredkin: exchanges `a` and `b` if `c` is 1 |

`Sdg Tdg SX P CY CZ CH CP CRX CRY CRZ CCX CSWAP` need version 0.4.0 or newer. `U` is not in a release yet: it works on the `master` branch, and comes with the first version after 0.4.1.

* Gate names are case-insensitive.
* The angle comes first, then the controls, then the qubits that the gate acts on.
* `P(θ, q)` and `RZ(θ, q)` differ only by a global phase, which nobody can measure. Their controlled versions `CP` and `CRZ` are different gates.
* A gate statement acts **in place**. `H(q);` changes `q` and does not create a new qubit.
* A single-qubit gate applied to a whole `qreg` is applied to every element: `H(r);` emits `h r[0]; h r[1]; ...`.
* A function with [`inout` parameters](affine-ownership.md#10-inout-qubits-come-back) can be used like a gate: `plus(q[0]);`.
* Multi-qubit gates need distinct qubits ([affine rule 2](affine-ownership.md#2-gates-borrow-in-place)).
* There is no `PI` constant yet. Write the number, or compute it from a `let`.

More gates are functions of the [library](standard-library.md#stdgates), such as `gates::ccz(a, b, c);`. It is not in a release yet, only on `master`.

Not available yet: the controlled version `CU`, gates with more than two controls, user-defined gates. See [NEXT_STEPS](../development/NEXT_STEPS.md).

### `U`: every gate on one qubit

> **Not in a release yet.** `U` works on the `master` branch, and comes with the first version after 0.4.1.

`U(θ, φ, λ, q)` takes three angles in radians and one qubit, or a whole `qreg`. It is short for three gates, and the output contains exactly these:

```rust
U(1.1, 0.4, -2.3, q);     // P(-2.3, q); RY(1.1, q); P(0.4, q);
```

```text
U(θ, φ, λ) = P(φ) · RY(θ) · P(λ), which is this matrix:

    cos(θ/2)           -e^{iλ} sin(θ/2)
    e^{iφ} sin(θ/2)    e^{i(φ+λ)} cos(θ/2)
```

| QCLang | Same as |
|---|---|
| `U(θ, 0, 0, q)` | `RY(θ, q)` |
| `U(θ, -1.5707963267948966, 1.5707963267948966, q)` | `RX(θ, q)` |
| `U(0, 0, λ, q)` | `P(λ, q)` |
| `U(1.5707963267948966, φ, λ, q)` | `U2Gate(φ, λ)` in Qiskit |
| `U(θ, φ, λ, q); U(-θ, -λ, -φ, q);` | nothing: the second one is the inverse |

* **The matrix is the one of `UGate` in Qiskit**, with the same global phase. A promise with `exactly` can rely on it.
* **Two gates of OpenQASM have the same angles and another global phase:** the built-in `U` of OpenQASM 3 is e^{iθ/2} times this matrix, and `u3` of `stdgates.inc` is e^{-i(φ+λ)/2} times it. No measurement can show the difference. The output uses neither of the two names, so it means the same for every reader.
* **`U` counts as three gates:** in `-f qir`, in `-f json`, and in the number of gates and the depth. On a `qreg`, these are three for each qubit.
* **`-O` does not make them fewer.** It has no rule for `p` and `ry`, so it does not merge angles, does not remove a `p(0)`, and does not remove a `U` next to its inverse. If the qubit is never measured, it [removes all three](../compiler/optimization.md#dead-qubit-elimination) like any other gate.

### Functions with the name of a gate

The names of the gates that version 0.3.0 had are reserved in upper and lower case, and so is `measure`. Your own function cannot have one of these names.

The newer gates, including `U`, are different, because older programs define functions such as `ccx` themselves. If a program has a function with the name of a newer gate, that function **replaces** the gate in the whole program:

```rust
fn ccx(a: qubit, b: qubit, c: qubit) -> (qubit, qubit, qubit) { ... }

ccx(a, b, c);    // your function
CCX(a, b, c);    // error: function 'CCX' not found (hint: did you mean 'ccx'?)
CZ(a, b);        // still the gate
```

In a program with [several files](modules.md), this counts only for the file that has the function.

## Measurement

```rust
let r: cbit = measure(q);         // measure into a fresh classical bit
mut cbit c[3];
c[2] = measure(q2);               // measure into a specific slot
```

* `measure` takes exactly one qubit and consumes it ([affine rule 3](affine-ownership.md#3-measurement-consumes)).
* A declaration in a loop makes a new register in each round: `cbit m = measure(q[i]);` gives `m`, `m_2`, `m_3`. The [names](../runtime/execution-model.md#registers) are described with the output.
* To measure a register into one register, declare it before the loop: `mut cbit c[3];`, then `for i in range(0, 3) { c[i] = measure(q[i]); }`.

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
