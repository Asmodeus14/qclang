// src/qir/mod.rs - COMPLETE FIXED VERSION
pub mod analysis;
pub mod builder;
pub mod operations;
pub mod optimizer;
pub mod types;

// Re-export public types
pub use analysis::QirAnalyzer;
pub use builder::QirBuilder;
pub use operations::{QirGate, QirOp};
pub use optimizer::QirOptimizer;
pub use types::{
    BitState, BlockId, CbitId, QirParam, QirType, QirValue, QubitId, SourceLoc, TempId,
};

use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub struct QirModule {
    pub name: String,
    pub version: String,
    pub functions: Vec<QirFunction>,
    pub global_qubits: Vec<QubitId>,
    pub global_cbits: Vec<CbitId>,
    pub metadata: HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QirFunction {
    pub name: String,
    pub params: Vec<QirParam>,
    pub return_type: QirType,
    pub entry_block: BlockId,
    pub blocks: HashMap<BlockId, QirBlock>,
    pub current_block: BlockId,
    pub next_block_id: usize,
    pub next_qubit_id: usize,
    pub next_cbit_id: usize,
    pub next_temp_id: usize,
    /// Source-level name of each qubit (e.g. `q[1]`, `a`), for diagnostics.
    pub qubit_names: HashMap<QubitId, String>,
    /// The variable that created each qubit and classical bit, for the names in the output. Those
    /// that no variable has created, as in `return measure(q);` in `main`, are missing.
    pub qubit_origins: HashMap<QubitId, Origin>,
    pub cbit_origins: HashMap<CbitId, Origin>,
}

/// A declaration that creates qubits or classical bits, as in `qubit anc = |0>;`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    pub name: String,
    /// In a loop or a function, a declaration can run several times. Each time has its own number.
    pub run: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QirBlock {
    pub id: BlockId,
    pub ops: Vec<QirOp>,
    /// Source location of each op (`locs[i]` belongs to `ops[i]`); `None` for
    /// compiler-generated ops. Use the `QirBlock` methods to keep both in sync.
    pub locs: Vec<Option<SourceLoc>>,
    pub predecessors: Vec<BlockId>,
    pub successors: Vec<BlockId>,
    pub live_qubits: HashSet<QubitId>,
    pub live_cbits: HashSet<CbitId>,
}

impl QirModule {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            version: "1.0.0".to_string(),
            functions: Vec::new(),
            global_qubits: Vec::new(),
            global_cbits: Vec::new(),
            metadata: HashMap::new(),
        }
    }

    pub fn add_function(&mut self, func: QirFunction) {
        self.functions.push(func);
    }

    pub fn add_global_qubit(&mut self) -> QubitId {
        let id = self.global_qubits.len();
        let qubit_id = QubitId::new(id);
        self.global_qubits.push(qubit_id);
        qubit_id
    }

    pub fn add_global_cbit(&mut self) -> CbitId {
        let id = self.global_cbits.len();
        let cbit_id = CbitId::new(id);
        self.global_cbits.push(cbit_id);
        cbit_id
    }

    fn all_ops(&self) -> impl Iterator<Item = &QirOp> {
        self.functions
            .iter()
            .flat_map(|f| f.blocks.values())
            .flat_map(|b| b.all_ops())
    }

    /// Number of qubits allocated by the module.
    pub fn qubit_count(&self) -> usize {
        self.global_qubits.len()
            + self
                .all_ops()
                .filter(|op| matches!(op, QirOp::AllocQubit { .. }))
                .count()
    }

    pub fn gate_count(&self) -> usize {
        self.all_ops()
            .filter(|op| matches!(op, QirOp::ApplyGate { .. }))
            .count()
    }

    pub fn measurement_count(&self) -> usize {
        self.all_ops()
            .filter(|op| matches!(op, QirOp::Measure { .. }))
            .count()
    }

    /// Render the module in a human-readable text form (`qclang compile -f qir`).
    ///
    /// This is QCLang's own internal IR. It is *not* the QIR Alliance /
    /// Microsoft LLVM-based Quantum Intermediate Representation.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        out.push_str(
            "; QCLang internal IR (not QIR-Alliance/LLVM QIR)
",
        );
        out.push_str(&format!(
            "module {}
",
            self.name
        ));
        for func in &self.functions {
            out.push_str(&format!(
                "
fn {}() {{
",
                func.name
            ));
            let mut ids: Vec<_> = func.blocks.keys().copied().collect();
            ids.sort_by_key(|b| b.id());
            for id in ids {
                out.push_str(&format!(
                    "  {}:
",
                    id
                ));
                format_block(&func.blocks[&id], "    ", &mut out);
            }
            out.push_str(
                "}
",
            );
        }
        out
    }
}

fn format_value(value: &QirValue) -> String {
    match value {
        QirValue::Qubit(q) => q.to_string(),
        QirValue::Cbit(c) => c.to_string(),
        QirValue::Int(i) => i.to_string(),
        QirValue::Float(f) => f.to_string(),
        QirValue::Bool(b) => b.to_string(),
        QirValue::String(s) => format!("{:?}", s),
        QirValue::Temp(t) => format!("%{}", t),
        QirValue::Variable(v) => format!("${}", v),
        QirValue::Null => "null".to_string(),
        QirValue::Tuple(vs) | QirValue::Array(vs) => format!(
            "[{}]",
            vs.iter().map(format_value).collect::<Vec<_>>().join(", ")
        ),
    }
}

fn format_block(block: &QirBlock, indent: &str, out: &mut String) {
    for op in &block.ops {
        if let QirOp::If {
            cbit,
            value,
            then_block,
            else_block,
        } = op
        {
            let inner = format!("{}  ", indent);
            out.push_str(&format!("{}if {} == {} {{\n", indent, cbit, value));
            format_block(then_block, &inner, out);
            if !else_block.ops.is_empty() {
                out.push_str(&format!("{}}} else {{\n", indent));
                format_block(else_block, &inner, out);
            }
            out.push_str(&format!("{}}}\n", indent));
        } else {
            out.push_str(&format!("{}{}\n", indent, format_op(op)));
        }
    }
}

fn format_op(op: &QirOp) -> String {
    match op {
        QirOp::AllocQubit { qubit, init_state } => {
            let ket = match init_state {
                Some(BitState::One) => "|1>",
                _ => "|0>",
            };
            format!("{} = alloc_qubit {}", qubit, ket)
        }
        QirOp::AllocCbit { cbit, .. } => format!("{} = alloc_cbit", cbit),
        QirOp::ApplyGate { gate, args, .. } => {
            let name = match gate {
                QirGate::CNOT => "cnot".to_string(),
                other => other.to_qasm_name(),
            };
            format!(
                "apply {} {}",
                name,
                args.iter().map(format_value).collect::<Vec<_>>().join(", ")
            )
        }
        QirOp::Measure { qubit, cbit } => format!("{} = measure {}", cbit, qubit),
        QirOp::Reset { qubit } => format!("reset {}", qubit),
        QirOp::Return { value: None } => "ret".to_string(),
        QirOp::Return { value: Some(v) } => format!("ret {}", format_value(v)),
        QirOp::Jump { target } => format!("jump {}", target),
        QirOp::Branch {
            cond,
            then_block,
            else_block,
        } => format!(
            "branch {} ? {} : {}",
            format_value(cond),
            then_block,
            else_block
        ),
        QirOp::Comment(text) => format!("; {}", text),
        other => format!("{:?}", other),
    }
}

impl QirFunction {
    pub fn new(name: &str, params: Vec<QirParam>, return_type: QirType) -> Self {
        let entry_block = BlockId::new(0);
        let mut blocks = HashMap::new();

        blocks.insert(entry_block, QirBlock::new(entry_block));

        Self {
            name: name.to_string(),
            params,
            return_type,
            entry_block,
            blocks,
            current_block: entry_block,
            next_block_id: 1,
            next_qubit_id: 0,
            next_cbit_id: 0,
            next_temp_id: 0,
            qubit_names: HashMap::new(),
            qubit_origins: HashMap::new(),
            cbit_origins: HashMap::new(),
        }
    }

    pub fn create_block(&mut self) -> BlockId {
        let id = BlockId::new(self.next_block_id);
        self.next_block_id += 1;

        self.blocks.insert(id, QirBlock::new(id));

        id
    }

    pub fn switch_to_block(&mut self, block_id: BlockId) {
        self.current_block = block_id;
    }

    pub fn get_current_block_mut(&mut self) -> &mut QirBlock {
        self.blocks.get_mut(&self.current_block).unwrap()
    }

    pub fn add_op(&mut self, op: QirOp) {
        self.get_current_block_mut().add_op(op);
    }

    /// Append an op that originates from `loc` in the source.
    pub fn add_op_at(&mut self, op: QirOp, loc: SourceLoc) {
        self.get_current_block_mut().add_op_at(op, Some(loc));
    }

    /// Human-readable description of a qubit: `q[1] (q1)` or just `q1`.
    pub fn describe_qubit(&self, qubit: QubitId) -> String {
        match self.qubit_names.get(&qubit) {
            Some(name) => format!("{} ({})", name, qubit),
            None => qubit.to_string(),
        }
    }

    pub fn add_jump(&mut self, target: BlockId) {
        let current = self.current_block;
        let target_block = self.blocks.get_mut(&target).unwrap();
        target_block.predecessors.push(current);

        let current_block = self.blocks.get_mut(&current).unwrap();
        current_block.successors.push(target);

        self.add_op(QirOp::Jump { target });
    }

    pub fn add_branch(&mut self, cond: QirValue, then_block: BlockId, else_block: BlockId) {
        let current = self.current_block;

        // Add predecessors
        let then_block_ref = self.blocks.get_mut(&then_block).unwrap();
        then_block_ref.predecessors.push(current);

        let else_block_ref = self.blocks.get_mut(&else_block).unwrap();
        else_block_ref.predecessors.push(current);

        // Add successors to current block
        let current_block = self.blocks.get_mut(&current).unwrap();
        current_block.successors.push(then_block);
        current_block.successors.push(else_block);

        self.add_op(QirOp::Branch {
            cond,
            then_block,
            else_block,
        });
    }

    pub fn allocate_qubit(&mut self) -> QubitId {
        let id = self.next_qubit_id;
        self.next_qubit_id += 1;
        QubitId::new(id)
    }

    pub fn allocate_cbit(&mut self) -> CbitId {
        let id = self.next_cbit_id;
        self.next_cbit_id += 1;
        CbitId::new(id)
    }

    pub fn allocate_temp(&mut self) -> TempId {
        let id = self.next_temp_id;
        self.next_temp_id += 1;
        TempId::new(id)
    }

    pub fn get_successors(&self, block_id: BlockId) -> Vec<BlockId> {
        self.blocks
            .get(&block_id)
            .map(|b| b.successors.clone())
            .unwrap_or_default()
    }

    pub fn get_predecessors(&self, block_id: BlockId) -> Vec<BlockId> {
        self.blocks
            .get(&block_id)
            .map(|b| b.predecessors.clone())
            .unwrap_or_default()
    }
}

impl QirBlock {
    pub fn new(id: BlockId) -> Self {
        Self {
            id,
            ops: Vec::new(),
            locs: Vec::new(),
            predecessors: Vec::new(),
            successors: Vec::new(),
            live_qubits: HashSet::new(),
            live_cbits: HashSet::new(),
        }
    }

    /// Every op in this block, including the ops inside each `If`.
    pub fn all_ops(&self) -> Vec<&QirOp> {
        let mut out = Vec::new();
        for op in &self.ops {
            out.push(op);
            if let QirOp::If {
                then_block,
                else_block,
                ..
            } = op
            {
                out.extend(then_block.all_ops());
                out.extend(else_block.all_ops());
            }
        }
        out
    }

    pub fn add_op(&mut self, op: QirOp) {
        self.add_op_at(op, None);
    }

    pub fn add_op_at(&mut self, op: QirOp, loc: Option<SourceLoc>) {
        self.ops.push(op);
        self.locs.push(loc);
    }

    /// Source location of op `i`, if known.
    pub fn loc(&self, i: usize) -> Option<SourceLoc> {
        self.locs.get(i).copied().flatten()
    }

    /// Keep only the ops for which `keep` returns true (and their locations).
    pub fn retain_ops(&mut self, mut keep: impl FnMut(&QirOp) -> bool) {
        let mask: Vec<bool> = self.ops.iter().map(&mut keep).collect();
        let mut i = 0;
        self.ops.retain(|_| {
            i += 1;
            mask[i - 1]
        });
        self.locs.resize(mask.len(), None);
        let mut j = 0;
        self.locs.retain(|_| {
            j += 1;
            mask[j - 1]
        });
    }

    /// Remove ops `range` (and their locations).
    pub fn remove_ops(&mut self, range: std::ops::Range<usize>) {
        self.ops.drain(range.clone());
        if self.locs.len() >= range.end {
            self.locs.drain(range);
        }
    }

    pub fn add_live_qubit(&mut self, qubit: QubitId) {
        self.live_qubits.insert(qubit);
    }

    pub fn remove_live_qubit(&mut self, qubit: &QubitId) {
        self.live_qubits.remove(qubit);
    }

    pub fn add_live_cbit(&mut self, cbit: CbitId) {
        self.live_cbits.insert(cbit);
    }

    pub fn remove_live_cbit(&mut self, cbit: &CbitId) {
        self.live_cbits.remove(cbit);
    }

    pub fn get_terminator(&self) -> Option<&QirOp> {
        self.ops.last()
    }

    pub fn is_terminated(&self) -> bool {
        matches!(
            self.ops.last(),
            Some(QirOp::Jump { .. }) | Some(QirOp::Branch { .. }) | Some(QirOp::Return { .. })
        )
    }
}
