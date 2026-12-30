# Optimization

Optimizations are **off by default** and enabled with `-O` (`qclang compile -O`). `qclang run` enables them unless `--no-opt` is given. The optimizer (`compiler/src/qir/optimizer.rs`) iterates two passes until neither changes the circuit, and the IR verifier then re-checks the result.

## Semantic contract

| Pass | Guarantee |
|---|---|
| Gate cancellation | Preserves the **entire final quantum state** (each removed pair is exactly the identity) |
| Dead-qubit elimination | Preserves the **joint distribution of all measured classical bits**. The state of unmeasured qubits may change. Skipped entirely for circuits with no measurement. |

Measurements and allocations are never removed.

## Gate cancellation

Removes two operations that are **adjacent in the op list** (nothing at all between them), act on **identical operand lists**, and are mutually inverse:

`H·H`, `X·X`, `Y·Y`, `Z·Z`, `CNOT·CNOT`, `CY·CY`, `CZ·CZ`, `CH·CH`, `SWAP·SWAP`, `CCX·CCX`, `CSWAP·CSWAP`, `S·S†`, `S†·S`, `T·T†`, `T†·T`.

The product of each pair is exactly the identity, without a global phase. *Identical* includes the order: `CZ(a, b) CZ(b, a)` is also the identity, but is not removed yet. Rotations with opposite angles are not removed either, and `P` and `RY` have no rule at all. So the three gates of a [`U`](../language/quantum-operations.md#u-every-gate-on-one-qubit) always stay, unless the qubit is dead.

After a removal the newly adjacent pair is examined, so `H X X H` disappears completely. The pass does not commute gates past each other: `H(a) H(b) H(a)` is left unchanged even though the two `H(a)` could cancel. Commutation-aware cancellation is on the [roadmap](../development/ROADMAP.md).

Each branch of an `if` on a measurement result is optimized on its own. Gates never cancel across an `if`, and an `if` with nothing left to do is removed.

## Dead-qubit elimination

A qubit is *live* if it is measured (also in a branch of an `if`), or if it shares a multi-qubit gate with a live qubit (the propagation runs to a fixed point and ignores gate order, which is conservative). Gates that touch only dead qubits are removed. Their qubits stay declared, so register numbering is unchanged.

Iterating with cancellation matters: in [`compiler/tests/golden/optimization.O.qc`](../../compiler/tests/golden/optimization.O.qc), a cancelled `CNOT` pair is what makes `scratch` dead.

## Example

![qclang compile examples/optimization.qc -O --show -o target/out](../assets/cli-optimize.svg)

`-o target/out` keeps the checked-in [`examples/optimization.qasm`](../../examples/optimization.qasm), which `qclang test examples` compares with the code *without* `-O`.

`examples/optimization.qc` has `H X X H` on `a`, `H` on `b` and `X` on an unmeasured `scratch` qubit. With `-O` only `h q[1]` and the two measurements remain.

## How the passes are tested

`compiler/tests/optimizer.rs` contains pass-specific tests and **randomized equivalence tests**. 400 random circuits with fixed seeds, which use every gate and are biased towards cancellable pairs, are compiled with and without `-O`. The emitted OpenQASM text is simulated by an independent statevector simulator (`compiler/tests/common/statevector.rs`, which does not reuse compiler code), and the tests require:

* identical final statevectors for measurement-free circuits;
* identical measured-bit distributions for circuits with measurements.

As a sanity check, adding an invalid rule (`T·T` cancels) makes the state-equivalence test fail.
