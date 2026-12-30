# The library `std`

`std` is part of the compiler. It needs no installation, no network and no path, and works in the same way in the program, the Python package and the [playground](https://asmodeus14.github.io/qclang/playground/).

> **Not in a release yet.** The library works on the `master` branch, and comes with the first version after 0.4.1. It starts with one function in each of two modules. The [RFC](../development/rfc-stdlib-and-modules.md#step-5-the-library) lists what is planned.

```rust
import std::gates;
import std::states;

fn main() -> int {
    qreg q[3] = |000>;
    states::ghz3(q);
    gates::ccz(q[0], q[1], q[2]);
    return 0;
}
```

[Modules](modules.md) describes `import`. All functions take their qubits as [`inout`](affine-ownership.md#10-inout-qubits-come-back), so the qubits stay with you. In the names and tables, `q[0]` is the digit on the left.

## `std::gates`

Gates that OpenQASM's `stdgates.inc` does not have. Source: [`std/gates.qc`](../../std/gates.qc).

### `ccz`

```rust
pub fn ccz(inout a: qubit, inout b: qubit, inout c: qubit)
```

`CZ` with two controls: \|111⟩ changes its sign, and everything else stays. The order of the three qubits does not matter. The output has `h`, `ccx` and `h`.

Checked for every input, against a second circuit without `ccx`.

## `std::states`

Entangled states of a few qubits. Source: [`std/states.qc`](../../std/states.qc).

### `ghz3`

```rust
pub fn ghz3(inout q: qreg[3])
```

The GHZ state: from \|000⟩, it makes (\|000⟩ + \|111⟩)/√2. All three qubits are 0, or all of them are 1. Nothing is promised for other inputs.

Checked for \|000⟩.

## New functions

[Rules for every function](../development/rfc-stdlib-and-modules.md#rules-for-every-function) says what a function in `std` needs. The most important ones: a promise for every input, with `exactly` unless the function measures, and a test that finds every gate that is left out.
