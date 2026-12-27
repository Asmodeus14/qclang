// src/qir/optimizer.rs - semantics-preserving circuit optimizations
//
// Both passes work on the op list produced by `QirBuilder`, and on the two
// lists inside each `If`. An `If` left with nothing to do is removed.
//
// * Gate cancellation removes a pair of *adjacent* operations that are
//   mutually inverse and act on exactly the same operands (H·H, X·X, CNOT·CNOT,
//   S·S†, ...). Adjacent means nothing at all sits between them in the op list,
//   so the pair is the identity and removing it preserves the full quantum
//   state. An `If` in between stops them from being adjacent. After a removal the newly adjacent pair is re-checked, so nested
//   patterns such as H X X H collapse completely.
//
// * Dead-qubit elimination removes gates on qubits that can never influence a
//   measurement: a qubit is live if it is measured or interacts (through a
//   multi-qubit gate) with a live qubit. This preserves the joint
//   distribution of all measured classical bits, but *not* the state of the
//   unmeasured qubits. It is therefore skipped for circuits without any
//   measurement, whose meaning is the whole final state.
use super::*;
use std::collections::HashSet;

pub struct QirOptimizer {
    pub enable_gate_cancellation: bool,
    pub enable_dead_qubit_elimination: bool,
}

impl QirOptimizer {
    pub fn new(enabled: bool) -> Self {
        Self {
            enable_gate_cancellation: enabled,
            enable_dead_qubit_elimination: enabled,
        }
    }

    pub fn optimize_module(&self, module: &mut QirModule) {
        for func in &mut module.functions {
            self.optimize_function(func);
        }
    }

    /// Run the enabled passes until neither changes the function. Each pass
    /// can expose work for the other: cancelling a CNOT pair may leave a qubit
    /// dead, and removing dead gates may make two gates adjacent.
    pub fn optimize_function(&self, func: &mut QirFunction) {
        loop {
            let before: usize = func.blocks.values().map(|b| b.all_ops().len()).sum();
            if self.enable_gate_cancellation {
                self.gate_cancellation(func);
            }
            if self.enable_dead_qubit_elimination {
                self.dead_qubit_elimination(func);
            }
            for block in func.blocks.values_mut() {
                remove_empty_ifs(block);
            }
            let after: usize = func.blocks.values().map(|b| b.all_ops().len()).sum();
            if after == before {
                break;
            }
        }
    }

    fn dead_qubit_elimination(&self, func: &mut QirFunction) {
        let mut live: HashSet<QubitId> = HashSet::new();
        for block in func.blocks.values() {
            for op in block.all_ops() {
                if let QirOp::Measure { qubit, .. } = op {
                    live.insert(*qubit);
                }
            }
        }
        if live.is_empty() {
            // No observable classical output: the circuit's meaning is its
            // full final state, so no gate is dead.
            return;
        }

        // Liveness propagates through multi-qubit gates (in either
        // direction, regardless of position) until a fixed point.
        let mut changed = true;
        while changed {
            changed = false;
            for block in func.blocks.values() {
                for op in block.all_ops() {
                    if let QirOp::ApplyGate { args, .. } = op {
                        let qubits = qubits_of(args);
                        if qubits.iter().any(|q| live.contains(q)) {
                            for q in qubits {
                                changed |= live.insert(q);
                            }
                        }
                    }
                }
            }
        }

        for block in func.blocks.values_mut() {
            remove_dead_ops(block, &live);
        }
    }

    fn gate_cancellation(&self, func: &mut QirFunction) {
        for block in func.blocks.values_mut() {
            cancel_gates(block);
        }
    }
}

/// The two blocks of every `If` in `block`.
fn inner_blocks(block: &mut QirBlock) -> impl Iterator<Item = &mut QirBlock> {
    block.ops.iter_mut().flat_map(|op| match op {
        QirOp::If {
            then_block,
            else_block,
            ..
        } => vec![then_block.as_mut(), else_block.as_mut()],
        _ => Vec::new(),
    })
}

fn cancel_gates(block: &mut QirBlock) {
    inner_blocks(block).for_each(cancel_gates);
    let mut i = 0;
    while i + 1 < block.ops.len() {
        let cancels = match (&block.ops[i], &block.ops[i + 1]) {
            (
                QirOp::ApplyGate {
                    gate: g1, args: a1, ..
                },
                QirOp::ApplyGate {
                    gate: g2, args: a2, ..
                },
            ) => a1 == a2 && gates_cancel(g1, g2),
            _ => false,
        };
        if cancels {
            block.remove_ops(i..i + 2);
            // Re-examine the pair that has just become adjacent.
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
}

fn remove_dead_ops(block: &mut QirBlock, live: &HashSet<QubitId>) {
    inner_blocks(block).for_each(|b| remove_dead_ops(b, live));
    block.retain_ops(|op| match op {
        QirOp::ApplyGate { args, .. } => {
            let qubits = qubits_of(args);
            qubits.is_empty() || qubits.iter().any(|q| live.contains(q))
        }
        QirOp::Reset { qubit } => live.contains(qubit),
        // Allocations are kept so that register indices stay stable.
        _ => true,
    });
}

fn remove_empty_ifs(block: &mut QirBlock) {
    inner_blocks(block).for_each(remove_empty_ifs);
    block.retain_ops(|op| {
        !matches!(op, QirOp::If { then_block, else_block, .. }
            if then_block.ops.is_empty() && else_block.ops.is_empty())
    });
}

fn qubits_of(args: &[QirValue]) -> Vec<QubitId> {
    let mut out = Vec::new();
    fn collect(v: &QirValue, out: &mut Vec<QubitId>) {
        match v {
            QirValue::Qubit(q) => out.push(*q),
            QirValue::Tuple(vs) | QirValue::Array(vs) => vs.iter().for_each(|v| collect(v, out)),
            _ => {}
        }
    }
    args.iter().for_each(|a| collect(a, &mut out));
    out
}

/// Is `g2 · g1` the identity when both act on identical operand lists?
///
/// The product has to be exactly 1, not only up to a global phase, because the pass preserves the
/// entire state. A controlled gate is its own inverse if the gate that it controls is, and
/// H² = X² = Y² = Z² = SWAP² = 1.
pub fn gates_cancel(g1: &QirGate, g2: &QirGate) -> bool {
    matches!(
        (g1, g2),
        (QirGate::H, QirGate::H)
            | (QirGate::X, QirGate::X)
            | (QirGate::Y, QirGate::Y)
            | (QirGate::Z, QirGate::Z)
            | (QirGate::CNOT, QirGate::CNOT)
            | (QirGate::SWAP, QirGate::SWAP)
            | (QirGate::CY, QirGate::CY)
            | (QirGate::CZ, QirGate::CZ)
            | (QirGate::CH, QirGate::CH)
            | (QirGate::Toffoli, QirGate::Toffoli)
            | (QirGate::Fredkin, QirGate::Fredkin)
            | (QirGate::S, QirGate::Sdg)
            | (QirGate::Sdg, QirGate::S)
            | (QirGate::T, QirGate::Tdg)
            | (QirGate::Tdg, QirGate::T)
    )
}
