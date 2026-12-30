// src/qir/operations.rs - COMPLETE FIXED VERSION
use super::types::{BitState, BlockId, CbitId, QirValue, QubitId, TempId};
use super::QirBlock;
use crate::ast::{BinaryOp as AstBinaryOp, Gate as AstGate, UnaryOp as AstUnaryOp};

#[derive(Debug, Clone, PartialEq)]
pub enum QirGate {
    // Standard gates
    H,
    X,
    Y,
    Z,
    CNOT,
    SWAP,

    // Phase gates
    T,
    Tdg,
    S,
    Sdg,
    /// diag(1, e^iθ). `RZ` is the same up to a global phase.
    P(f64),

    /// The square root of `X`: `SX · SX = X` exactly. `RX(π/2)` is the same up to a global phase.
    SX,

    // Rotation gates
    RX(f64),
    RY(f64),
    RZ(f64),
    U3(f64, f64, f64),

    // Controlled gates: the control is the first operand.
    CY,
    CZ,
    CH,
    CP(f64),
    CRX(f64),
    CRY(f64),
    CRZ(f64),

    // Multi-qubit gates
    /// `CCX` in a program: two controls, then the target.
    Toffoli,
    /// `CSWAP` in a program: one control, then the two qubits to swap.
    Fredkin,

    // Custom gates
    Custom {
        name: String,
        matrix: Vec<Vec<f64>>,
    },
}

/// The name in a program, for messages.
impl std::fmt::Display for QirGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QirGate::Toffoli => f.write_str("CCX"),
            QirGate::Fredkin => f.write_str("CSWAP"),
            other => write!(f, "{:?}", other),
        }
    }
}

impl QirGate {
    pub fn arity(&self) -> usize {
        match self {
            QirGate::H
            | QirGate::X
            | QirGate::Y
            | QirGate::Z
            | QirGate::T
            | QirGate::Tdg
            | QirGate::S
            | QirGate::Sdg
            | QirGate::P(_)
            | QirGate::SX
            | QirGate::RX(_)
            | QirGate::RY(_)
            | QirGate::RZ(_)
            | QirGate::U3(_, _, _) => 1,
            QirGate::CNOT
            | QirGate::SWAP
            | QirGate::CY
            | QirGate::CZ
            | QirGate::CH
            | QirGate::CP(_)
            | QirGate::CRX(_)
            | QirGate::CRY(_)
            | QirGate::CRZ(_) => 2,
            QirGate::Toffoli | QirGate::Fredkin => 3,
            QirGate::Custom { matrix, .. } => {
                let size = matrix.len();
                (size as f64).log2().round() as usize
            }
        }
    }

    pub fn is_clifford(&self) -> bool {
        matches!(
            self,
            QirGate::H
                | QirGate::X
                | QirGate::Y
                | QirGate::Z
                | QirGate::CNOT
                | QirGate::CY
                | QirGate::CZ
                | QirGate::S
                | QirGate::Sdg
                | QirGate::SX
        )
    }

    pub fn is_universal(&self) -> bool {
        matches!(self, QirGate::U3(_, _, _))
    }

    /// The gates that an AST gate stands for, in the order in which they run. `angles` must be
    /// the compile-time values of [`AstGate::angles`].
    pub fn from_ast_gate(gate: &AstGate, angles: &[f64]) -> Option<Vec<Self>> {
        let angle = angles.first().copied();
        let gate = match gate {
            AstGate::H => Some(QirGate::H),
            AstGate::X => Some(QirGate::X),
            AstGate::Y => Some(QirGate::Y),
            AstGate::Z => Some(QirGate::Z),
            AstGate::S => Some(QirGate::S),
            AstGate::Sdg => Some(QirGate::Sdg),
            AstGate::T => Some(QirGate::T),
            AstGate::Tdg => Some(QirGate::Tdg),
            AstGate::SX => Some(QirGate::SX),
            AstGate::P(_) => angle.map(QirGate::P),
            AstGate::RX(_) => angle.map(QirGate::RX),
            AstGate::RY(_) => angle.map(QirGate::RY),
            AstGate::RZ(_) => angle.map(QirGate::RZ),
            // As a product of matrices, this is P(phi) · RY(theta) · P(lambda). Not `U3`: the `u3`
            // of OpenQASM and its built-in `U` have other global phases.
            AstGate::U(..) => {
                let &[theta, phi, lambda] = angles else {
                    return None;
                };
                return Some(vec![
                    QirGate::P(lambda),
                    QirGate::RY(theta),
                    QirGate::P(phi),
                ]);
            }
            AstGate::CNOT => Some(QirGate::CNOT),
            AstGate::CY => Some(QirGate::CY),
            AstGate::CZ => Some(QirGate::CZ),
            AstGate::CH => Some(QirGate::CH),
            AstGate::CP(_) => angle.map(QirGate::CP),
            AstGate::CRX(_) => angle.map(QirGate::CRX),
            AstGate::CRY(_) => angle.map(QirGate::CRY),
            AstGate::CRZ(_) => angle.map(QirGate::CRZ),
            AstGate::SWAP => Some(QirGate::SWAP),
            AstGate::CCX => Some(QirGate::Toffoli),
            AstGate::CSWAP => Some(QirGate::Fredkin),
        };
        gate.map(|gate| vec![gate])
    }

    pub fn to_qasm_name(&self) -> String {
        match self {
            QirGate::H => "h".to_string(),
            QirGate::X => "x".to_string(),
            QirGate::Y => "y".to_string(),
            QirGate::Z => "z".to_string(),
            QirGate::CNOT => "cx".to_string(),
            QirGate::SWAP => "swap".to_string(),
            QirGate::T => "t".to_string(),
            QirGate::Tdg => "tdg".to_string(),
            QirGate::S => "s".to_string(),
            QirGate::Sdg => "sdg".to_string(),
            QirGate::P(angle) => format!("p({})", angle),
            QirGate::SX => "sx".to_string(),
            QirGate::RX(angle) => format!("rx({})", angle),
            QirGate::RY(angle) => format!("ry({})", angle),
            QirGate::RZ(angle) => format!("rz({})", angle),
            QirGate::U3(theta, phi, lambda) => format!("u3({}, {}, {})", theta, phi, lambda),
            QirGate::CY => "cy".to_string(),
            QirGate::CZ => "cz".to_string(),
            QirGate::CH => "ch".to_string(),
            QirGate::CP(angle) => format!("cp({})", angle),
            QirGate::CRX(angle) => format!("crx({})", angle),
            QirGate::CRY(angle) => format!("cry({})", angle),
            QirGate::CRZ(angle) => format!("crz({})", angle),
            QirGate::Toffoli => "ccx".to_string(),
            QirGate::Fredkin => "cswap".to_string(),
            QirGate::Custom { .. } => format!("// {:?}", self),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum QirOp {
    // Quantum operations
    /// Allocate a fresh qubit in the given computational basis state.
    AllocQubit {
        qubit: QubitId,
        init_state: Option<BitState>,
    },
    ApplyGate {
        gate: QirGate,
        args: Vec<QirValue>,
        result: Option<TempId>,
    },
    Measure {
        qubit: QubitId,
        cbit: CbitId,
    },
    Reset {
        qubit: QubitId,
    },

    // Classical operations
    /// Allocate a fresh classical bit.
    AllocCbit {
        cbit: CbitId,
        init_value: Option<u8>,
    },
    ClassicalAssign {
        target: TempId,
        value: QirValue,
    },
    BinaryOp {
        op: AstBinaryOp,
        lhs: QirValue,
        rhs: QirValue,
        result: TempId,
    },
    UnaryOp {
        op: AstUnaryOp,
        operand: QirValue,
        result: TempId,
    },

    // Control flow
    /// Run `then_block` if the classical bit equals `value` when the circuit
    /// gets here, otherwise `else_block`. The two blocks belong to this op:
    /// they are not in `QirFunction::blocks` and have no terminator.
    If {
        cbit: CbitId,
        value: bool,
        then_block: Box<QirBlock>,
        else_block: Box<QirBlock>,
    },
    Jump {
        target: BlockId,
    },
    Branch {
        cond: QirValue,
        then_block: BlockId,
        else_block: BlockId,
    },
    Return {
        value: Option<QirValue>,
    },

    // Memory operations
    Load {
        ptr: TempId,
        result: TempId,
    },
    Store {
        ptr: TempId,
        value: QirValue,
    },
    GetElementPtr {
        base: TempId,
        indices: Vec<usize>,
        result: TempId,
    },

    // Struct operations
    MakeStruct {
        field_values: Vec<QirValue>,
        result: TempId,
    },
    ExtractField {
        struct_val: QirValue,
        field_index: usize,
        result: TempId,
    },
    InsertField {
        struct_val: QirValue,
        field_index: usize,
        value: QirValue,
        result: TempId,
    },

    // Array operations
    MakeArray {
        elements: Vec<QirValue>,
        result: TempId,
    },
    ArrayGet {
        array: QirValue,
        index: usize,
        result: TempId,
    },
    ArraySet {
        array: QirValue,
        index: usize,
        value: QirValue,
        result: TempId,
    },

    // Special operations
    Phi {
        incoming: Vec<(BlockId, QirValue)>,
        result: TempId,
    },
    Comment(String),
}
