// src/qir/analysis.rs - structural and linearity verification of QIR
//
// The verifier runs on the lowered (fully unrolled) IR, before and after
// optimization. Because loops are unrolled and every operand is a concrete
// qubit id, it can check the affine rules *exactly*, including uses that the
// AST-level ownership checker cannot resolve (e.g. `measure(q[i])` in a loop).
// The two blocks of an `If` are checked separately; a qubit measured in either
// one counts as measured afterwards.
use super::*;
use crate::ast::Span;
use crate::diagnostic::{Diagnostic, Phase};
use std::collections::{HashMap, HashSet};

/// What is known at one point of the circuit.
#[derive(Clone, Default)]
struct State {
    qubits: HashSet<QubitId>,
    cbits: HashSet<CbitId>,
    /// Where each measured qubit was measured.
    measured: HashMap<QubitId, Option<SourceLoc>>,
}

const BUG: &str = "IR verification error";

pub struct QirAnalyzer {
    errors: Vec<Diagnostic>,
}

impl Default for QirAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl QirAnalyzer {
    pub fn new() -> Self {
        Self { errors: Vec::new() }
    }

    /// Verify a module. Returns `true` when no errors were found.
    pub fn analyze_module(&mut self, module: &QirModule) -> bool {
        self.errors.clear();
        for func in &module.functions {
            self.analyze_function(func);
        }
        self.errors.is_empty()
    }

    pub fn analyze_function(&mut self, func: &QirFunction) {
        self.check_block_structure(func);
        self.check_qubit_linearity(func);
    }

    fn check_block_structure(&mut self, func: &QirFunction) {
        if !func.blocks.contains_key(&func.entry_block) {
            self.bug(format!("Function {} has no entry block", func.name));
        }
        for (block_id, block) in &func.blocks {
            if !block.is_terminated() {
                self.bug(format!(
                    "Block {} in function {} doesn't end with a terminator",
                    block_id, func.name
                ));
            }
            if let Some(pos) = block.ops.iter().position(|op| {
                matches!(
                    op,
                    QirOp::Jump { .. } | QirOp::Branch { .. } | QirOp::Return { .. }
                )
            }) {
                if pos + 1 != block.ops.len() {
                    self.bug(format!(
                        "Block {} in function {} has operations after its terminator",
                        block_id, func.name
                    ));
                }
            }
        }
    }

    /// Walk the entry block in order and check the affine discipline on
    /// concrete qubits: every operand is allocated, no qubit is used after it
    /// was measured, and no gate names the same qubit twice.
    fn check_qubit_linearity(&mut self, func: &QirFunction) {
        if func.blocks.len() != 1 {
            self.bug(format!(
                "Function {} has {} blocks; only straight-line circuits are supported by the verifier",
                func.name,
                func.blocks.len()
            ));
            return;
        }
        let Some(block) = func.blocks.get(&func.entry_block) else {
            return;
        };

        self.check_block(func, block, &mut State::default());
    }

    fn check_block(&mut self, func: &QirFunction, block: &QirBlock, state: &mut State) {
        let name = |q: &QubitId| func.describe_qubit(*q);

        for (i, op) in block.ops.iter().enumerate() {
            let loc = block.loc(i);
            if let QirOp::If {
                then_block,
                else_block,
                ..
            } = op
            {
                let mut other = state.clone();
                self.check_block(func, then_block, state);
                self.check_block(func, else_block, &mut other);
                state.qubits.extend(other.qubits);
                state.cbits.extend(other.cbits);
                state.measured.extend(other.measured);
            }
            let bug = |message: String| {
                let mut bug = Diagnostic::internal(BUG, message);
                bug.span = loc.map(Span::from);
                bug
            };
            // What the ownership checker cannot see before loops are unrolled.
            let misuse = |message: String, hint: &str, cause: Option<(SourceLoc, &str)>| {
                let place = loc.map(Span::from).unwrap_or_default();
                let error = Diagnostic::error(Phase::Verifier, &place, message, hint);
                match cause {
                    Some((l, label)) => {
                        let detail = format!(" ({} at line {})", label.replace(" here", ""), l);
                        error.relate(&l.into(), label, detail)
                    }
                    None => error,
                }
            };
            match op {
                QirOp::AllocQubit { qubit, .. } => {
                    if !state.qubits.insert(*qubit) {
                        self.errors
                            .push(bug(format!("Qubit {} is allocated twice", name(qubit))));
                    }
                }
                QirOp::AllocCbit { cbit, .. } => {
                    state.cbits.insert(*cbit);
                }
                QirOp::If {
                    cbit,
                    then_block,
                    else_block,
                    ..
                } => {
                    if !state.cbits.contains(cbit) {
                        self.errors.push(bug(format!(
                            "`if` tests unallocated classical bit {}",
                            cbit
                        )));
                    }
                    if then_block.is_terminated() || else_block.is_terminated() {
                        self.errors
                            .push(bug("A block of an `if` ends with a terminator".to_string()));
                    }
                }
                QirOp::ApplyGate { gate, args, .. } => {
                    let mut seen = HashSet::new();
                    for arg in args {
                        let QirValue::Qubit(q) = arg else {
                            self.errors.push(bug(format!(
                                "Gate {:?} has a non-qubit operand {:?}",
                                gate, arg
                            )));
                            continue;
                        };
                        if !state.qubits.contains(q) {
                            self.errors.push(bug(format!(
                                "Gate {:?} uses unallocated qubit {}",
                                gate,
                                name(q)
                            )));
                        }
                        if let Some(m) = state.measured.get(q) {
                            self.errors.push(misuse(
                                format!(
                                    "Qubit {} is used by gate {:?} after it was measured",
                                    name(q),
                                    gate
                                ),
                                "Measurement consumes the qubit. Do this before measuring, or use a new qubit",
                                m.map(|m| (m, "measured here")),
                            ));
                        }
                        if !seen.insert(*q) {
                            self.errors.push(misuse(
                                format!("Gate {:?} names qubit {} more than once", gate, name(q)),
                                "A multi-qubit gate needs distinct qubits",
                                None,
                            ));
                        }
                    }
                    if args.len() != gate.arity() {
                        self.errors.push(bug(format!(
                            "Gate {:?} expects {} operand(s), got {}",
                            gate,
                            gate.arity(),
                            args.len()
                        )));
                    }
                }
                QirOp::Measure { qubit, cbit } => {
                    if !state.qubits.contains(qubit) {
                        self.errors.push(bug(format!(
                            "Measurement of unallocated qubit {}",
                            name(qubit)
                        )));
                    }
                    if !state.cbits.contains(cbit) {
                        self.errors.push(bug(format!(
                            "Measurement into unallocated classical bit {}",
                            cbit
                        )));
                    }
                    if let Some(m) = state.measured.get(qubit) {
                        self.errors.push(misuse(
                            format!("Qubit {} is measured more than once", name(qubit)),
                            "Measurement consumes a qubit; use the first result again instead",
                            m.map(|m| (m, "first measured here")),
                        ));
                    } else {
                        state.measured.insert(*qubit, loc);
                    }
                }
                QirOp::Reset { qubit } => {
                    state.measured.remove(qubit);
                }
                QirOp::Return { .. } | QirOp::Comment(_) => {}
                other => self.errors.push(bug(format!(
                    "Operation {:?} is not understood by the verifier",
                    other
                ))),
            }
        }
    }

    /// The errors of the last call to `analyze_module`.
    pub fn get_errors(&self) -> &[Diagnostic] {
        &self.errors
    }

    /// The circuit is not what the builder or the optimizer should have made.
    fn bug(&mut self, message: String) {
        self.errors.push(Diagnostic::internal(BUG, message));
    }
}
