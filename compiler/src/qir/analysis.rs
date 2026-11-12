// src/qir/analysis.rs - structural and linearity verification of QIR
//
// The verifier runs on the lowered (fully unrolled) IR, before and after
// optimization. Because loops are unrolled and every operand is a concrete
// qubit id, it can check the affine rules *exactly*, including uses that the
// AST-level ownership checker cannot resolve (e.g. `measure(q[i])` in a loop).
use super::*;
use std::collections::{HashMap, HashSet};

pub struct QirAnalyzer {
    errors: Vec<String>,
    warnings: Vec<String>,
}

impl Default for QirAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl QirAnalyzer {
    pub fn new() -> Self {
        Self {
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// Verify a module. Returns `true` when no errors were found.
    pub fn analyze_module(&mut self, module: &QirModule) -> bool {
        self.errors.clear();
        self.warnings.clear();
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
            self.errors
                .push(format!("Function {} has no entry block", func.name));
        }
        for (block_id, block) in &func.blocks {
            if !block.is_terminated() {
                self.errors.push(format!(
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
                    self.errors.push(format!(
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
            self.errors.push(format!(
                "Function {} has {} blocks; only straight-line circuits are supported by the verifier",
                func.name,
                func.blocks.len()
            ));
            return;
        }
        let Some(block) = func.blocks.get(&func.entry_block) else {
            return;
        };

        let mut allocated: HashSet<QubitId> = HashSet::new();
        let mut cbits: HashSet<CbitId> = HashSet::new();
        // qubit -> where it was measured
        let mut measured: HashMap<QubitId, Option<SourceLoc>> = HashMap::new();
        let name = |q: &QubitId| func.describe_qubit(*q);
        let at = |loc: Option<SourceLoc>| match loc {
            Some(l) => format!(" (measured at line {})", l),
            None => String::new(),
        };

        for (i, op) in block.ops.iter().enumerate() {
            let loc = block.loc(i);
            let mut error = |message: String| {
                self.errors.push(match loc {
                    Some(l) => format!("line {}: {}", l, message),
                    None => message,
                })
            };
            match op {
                QirOp::AllocQubit { qubit, .. } => {
                    if !allocated.insert(*qubit) {
                        error(format!("Qubit {} is allocated twice", name(qubit)));
                    }
                }
                QirOp::AllocCbit { cbit, .. } => {
                    cbits.insert(*cbit);
                }
                QirOp::ApplyGate { gate, args, .. } => {
                    let mut seen = HashSet::new();
                    for arg in args {
                        let QirValue::Qubit(q) = arg else {
                            error(format!("Gate {:?} has a non-qubit operand {:?}", gate, arg));
                            continue;
                        };
                        if !allocated.contains(q) {
                            error(format!(
                                "Gate {:?} uses unallocated qubit {}",
                                gate,
                                name(q)
                            ));
                        }
                        if let Some(m) = measured.get(q) {
                            error(format!(
                                "Qubit {} is used by gate {:?} after it was measured{}",
                                name(q),
                                gate,
                                at(*m)
                            ));
                        }
                        if !seen.insert(*q) {
                            error(format!(
                                "Gate {:?} names qubit {} more than once",
                                gate,
                                name(q)
                            ));
                        }
                    }
                    if args.len() != gate.arity() {
                        error(format!(
                            "Gate {:?} expects {} operand(s), got {}",
                            gate,
                            gate.arity(),
                            args.len()
                        ));
                    }
                }
                QirOp::Measure { qubit, cbit } => {
                    if !allocated.contains(qubit) {
                        error(format!("Measurement of unallocated qubit {}", name(qubit)));
                    }
                    if !cbits.contains(cbit) {
                        error(format!(
                            "Measurement into unallocated classical bit {}",
                            cbit
                        ));
                    }
                    if let Some(m) = measured.get(qubit) {
                        error(format!(
                            "Qubit {} is measured more than once{}",
                            name(qubit),
                            at(*m).replace("measured at", "first measured at")
                        ));
                    } else {
                        measured.insert(*qubit, loc);
                    }
                }
                QirOp::Reset { qubit } => {
                    measured.remove(qubit);
                }
                QirOp::Return { .. } | QirOp::Comment(_) => {}
                other => self.warnings.push(format!(
                    "Operation {:?} is not understood by the verifier",
                    other
                )),
            }
        }
    }

    pub fn get_errors(&self) -> &[String] {
        &self.errors
    }

    pub fn get_warnings(&self) -> &[String] {
        &self.warnings
    }
}
