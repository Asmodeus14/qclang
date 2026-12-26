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
| classical code | evaluated before execution; contributes no operations |

The gate matrices are the standard `stdgates.inc` definitions (see [quantum operations](../language/quantum-operations.md)). In particular, `RZ(θ) = diag(e^{-iθ/2}, e^{iθ/2})`, which differs from `U1(θ)` by a global phase.

## Observable behaviour

The observable result of a program is the **joint distribution of its classical bits**. Global phase, the final state of measured qubits, and the return value of `main` are not observable in the emitted circuit.

This is why dead-qubit elimination is valid: removing gates on qubits that are never measured and never interact with measured qubits cannot change the joint distribution. It is also why the pass is skipped when there are no measurements. Then the only meaning left is the whole state, which a user may combine with their own measurements.

## Why affine and not linear

Discarding a qubit (never measuring it) is physically harmless: it amounts to tracing it out. Copying it is impossible (no-cloning), and using it after measurement refers to a state that no longer exists in superposition. So *use at most once* is the right default. Linearity (*exactly once*) would additionally force explicit `reset`/`discard`; it is a candidate extension (LT-1 in the roadmap).

Gates on a discarded qubit are different. If the qubit never interacts with anything that is measured or returned, they cannot change any result, so they are almost certainly a mistake. A function with such gates is rejected (see [Gates need a purpose](../language/affine-ownership.md#9-gates-need-a-purpose)).

## Measurement and reuse

QCLang currently forbids any use of a measured qubit, including re-preparing it, because there is no `reset` statement. Adding `reset(q)` would make the qubit usable again, in state |0⟩. The verifier already treats `Reset` as restoring usability.

## Open questions

* **Borrowing.** Should a function that only applies gates take `&qubit` and leave ownership with the caller? (Roadmap LT-1.)
* **Classical feed-forward.** With `if (m == 1) { X(q); }`, the meaning of a program is a mixture over measurement results. `tests/stage1/exact.py` therefore compares classical-quantum states: for every combination of measured bits, its probability and the quantum state left behind. `compiler/src/statevector.rs` follows the same branches inside the compiler. The simulator for OpenQASM text in `compiler/tests/common/` still covers only programs without such an `if`.
* **Global phase in optimization.** Rotation merging is exact, but folding `RZ(2π)` to the identity is only correct up to global phase. That is unobservable, but it matters if circuits are later used as controlled sub-circuits.
