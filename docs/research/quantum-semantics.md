# Quantum semantics of QCLang (informal)

This note states what a QCLang program *means*, so that compiler transformations can be judged against it.

## State

The quantum state is a unit vector in (ℂ²)^⊗n, where n is the number of allocated qubits, and allocation tensors on a fresh |0⟩ (or |1⟩). Qubit *k* is the *k*-th allocated qubit in program order. The classical state is the store of compile-time values, plus one bit per allocated `cbit`.

## Operations

| Construct | Denotation |
|---|---|
| `qubit q = \|b>` | ψ ↦ ψ ⊗ \|b⟩ |
| gate `G(q1, …)` | ψ ↦ (G on q1… ⊗ I elsewhere) ψ, with distinct q's (otherwise the operator is undefined, hence the affine rule) |
| `measure(q)` | projective Z measurement: outcome *m* with probability ‖Πₘψ‖²; post-state Πₘψ/‖Πₘψ‖; writes *m* to a fresh cbit; *q* is removed from the set of usable qubits |
| call `f(a, …)` | the operations of the body of `f`, with the qubits of the arguments in place of the parameters |
| classical code | evaluated before execution; contributes no operations |

The gate matrices are the standard `stdgates.inc` definitions (see [quantum operations](../language/quantum-operations.md)). In particular, `RZ(θ) = diag(e^{-iθ/2}, e^{iθ/2})`, which differs from `U1(θ)` by a global phase.

## Observable behaviour

The observable result of a program is the **joint distribution of its classical bits**. Global phase, the final state of measured qubits, and the return value of `main` are not observable in the emitted circuit.

This is why dead-qubit elimination is valid: removing gates on qubits that are never measured and never interact with measured qubits cannot change the joint distribution. It is also why the pass is skipped when there are no measurements. Then the only meaning left is the whole state, which a user may combine with their own measurements.

## Why affine and not linear

Discarding a qubit (never measuring it) is physically harmless: it amounts to tracing it out. Copying it is impossible (no-cloning), and using it after measurement refers to a state that no longer exists in superposition. So *use at most once* is the right default. Linearity (*exactly once*) would additionally force explicit `reset`/`discard`; it is a candidate extension (LT-1 in the roadmap).

Gates on a discarded qubit are different. If the qubit never interacts with anything that is measured or returned, they cannot change any result, so they are almost certainly a mistake. A function with such gates is rejected (see [Gates need a purpose](../language/affine-ownership.md#9-gates-need-a-purpose)).

## Borrowing for one call

A parameter without `inout` takes its qubits. With `inout`, the caller lends them until the function ends. Both kinds of call have the same denotation. What differs is the set of usable qubits:

| Parameter | After the call |
|---|---|
| without `inout` | the qubits of the argument are not usable. Those that `f` returns are usable under their new name |
| `inout` | the qubits of the argument are usable, under the same names as before |

This is sound under two conditions, and the compiler checks both:

1. **Every qubit of an `inout` parameter is usable at every end of the function.** This is checked on the function alone, on all paths. A branch is joined as in every other place: a qubit that is consumed on one path counts as consumed. A loop over an `inout` qubit would consume it again on the next round, so any use that consumes it in a loop is an error, also if the loop never runs. A gate used as a value moves its operand, and there is no way to give a parameter another qubit, so "usable" means "the same qubit as at the start".
2. **During a call, the qubits of an `inout` argument belong to that parameter only.** They are not in any other argument, and no argument after it measures or moves them. Otherwise two names in the function would stand for one qubit, and a gate on both would have no meaning. Names and constant indices are compared in the source. Computed indices are compared after the loops are unrolled, on the numbers of the qubits.

From 1 and 2 follows that a call with `inout` acts like a gate statement for the rules of the caller: it consumes nothing, so it can stand in a loop or in one branch of an `if`. An `inout` parameter cannot be stored or returned, so nothing outlives the call, and no lifetimes are needed.

For a promise, the result of a function is a state on its `inout` parameters, in their order, followed by the returned qubits and bits. A function with `inout` parameters that returns `v` therefore means the same as one that takes and returns them: `(a, b, v)`.

## Measurement and reuse

QCLang currently forbids any use of a measured qubit, including re-preparing it, because there is no `reset` statement. Adding `reset(q)` would make the qubit usable again, in state |0⟩. The verifier already treats `Reset` as restoring usability.

## Open questions

* **Classical feed-forward.** With `if (m == 1) { X(q); }`, the meaning of a program is a mixture over measurement results. `tests/stage1/exact.py` therefore compares classical-quantum states: for every combination of measured bits, its probability and the quantum state left behind. `compiler/src/statevector.rs` follows the same branches inside the compiler. The simulator for OpenQASM text in `compiler/tests/common/` still covers only programs without such an `if`.
* **Global phase in optimization.** Rotation merging is exact, but folding `RZ(2π)` to the identity is only correct up to global phase. That is unobservable, but it matters if circuits are later used as controlled sub-circuits.
