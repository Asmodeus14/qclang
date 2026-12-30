# Intermediate representation

> **Naming.** The directory `compiler/src/qir/` and the types `QirModule`, `QirOp`, … refer to **QCLang's own internal IR**. It is unrelated to the [QIR Alliance](https://www.qir-alliance.org/) *Quantum Intermediate Representation* (an LLVM-IR-based standard). QCLang does not read or write QIR-Alliance QIR. Exporting to it is a [roadmap](../development/ROADMAP.md) research item.

## Structure

```text
QirModule { name, functions: [QirFunction], ... }
QirFunction { name, return_type, entry_block, blocks: {BlockId -> QirBlock} }
QirBlock { ops: [QirOp], locs: [Option<SourceLoc>], ... }   // locs[i] = source line:column of ops[i]
```

After lowering, a module contains exactly **one function (`main`) with one block**. An `If` operation holds two more blocks of its own. All classical computation has already been evaluated (see [Classical control flow](../language/classical-control-flow.md)).

## Operations actually produced

| Op | Text form | Meaning |
|---|---|---|
| `AllocQubit { qubit, init_state }` | `q3 = alloc_qubit \|1>` | fresh qubit in a basis state |
| `AllocCbit { cbit, .. }` | `c0 = alloc_cbit` | fresh classical bit (0) |
| `ApplyGate { gate, args, .. }` | `apply cnot q0, q1` | gate on concrete qubits (`args` are `QirValue::Qubit`) |
| `Measure { qubit, cbit }` | `c0 = measure q0` | Z-basis measurement |
| `If { cbit, value, then_block, else_block }` | `if c0 == true { ... } else { ... }` | run one of two blocks, depending on a measured bit |
| `Return { .. }` | `ret` | block terminator |

Gates: `H X Y Z S Sdg T Tdg SX P(θ) RX(θ) RY(θ) RZ(θ) CNOT CY CZ CH CP(θ) CRX(θ) CRY(θ) CRZ(θ) SWAP Toffoli Fredkin`. A program calls the last two `CCX` and `CSWAP`. `U` is not a gate of the IR: it becomes `P(λ)`, `RY(θ)` and `P(φ)`, which are three gates with the location of the call. `U3` and `Custom` exist too, but the front end does not produce them. The text form uses the names of OpenQASM, except for `cnot`.

`QirOp` also defines classical, memory, struct, array and control-flow operations (`BinaryOp`, `Load`, `Phi`, `Branch`, …). **The builder does not produce them**, the verifier rejects them, and the emitter cannot express them. They are left over from an earlier design; see task 2 in [NEXT_STEPS](../development/NEXT_STEPS.md).

## Source locations

Every op the builder emits is tagged with the `line:column` of the construct it came from (`QirBlock::locs`), and `QirFunction::qubit_names` maps each qubit id to its source name (`q[1]`, `anc`, `p.a`). The optimizer keeps `locs` in sync when it removes ops. The verifier uses both to report errors such as `qubit q[1] (q1) is measured more than once`, and to point at both measurements in the source.

## Identity of qubits and bits

Qubits and classical bits have explicit ids (`QubitId`, `CbitId`) assigned in allocation order. Aliases in the source (`let b: qubit = a;`) refer to the same id. `qubit_origins` and `cbit_origins` hold the variable that created each one. The emitter makes a [register](../runtime/execution-model.md#registers) from neighbours with the same origin.

## Text dump

`qclang compile file.qc -f qir` writes `file.qir.txt`:

```text
; QCLang internal IR (not QIR-Alliance/LLVM QIR)
module main

fn main() {
  b0:
    q0 = alloc_qubit |0>
    q1 = alloc_qubit |0>
    apply h q0
    apply cnot q0, q1
    c0 = alloc_cbit
    c0 = measure q0
    c1 = alloc_cbit
    c1 = measure q1
    ret
}
```

This is debugging output. There is no parser for it yet, and its format is not stable.

![Source to IR to QASM](../assets/ir-lowering.svg)

## Verification

`QirAnalyzer::analyze_module` returns `false` and records errors when:

* a block lacks a terminator or has operations after it, or a function has more than one block;
* a qubit is used before allocation or allocated twice;
* a gate or measurement uses a qubit after it was measured, or a qubit is measured twice;
* a gate names a qubit twice or has the wrong arity;
* a measurement targets an unallocated cbit.

It runs after lowering and again after optimization.
