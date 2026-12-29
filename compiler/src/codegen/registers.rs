// src/codegen/registers.rs - the registers of the output and their names
//
// Each declaration that creates qubits or classical bits becomes one register
// with its name. Those without a variable share a register `q` or `c` with
// their neighbours. The registers keep the order in which the program creates
// them, so states and counts are the same as with a single register.
use crate::qir::{Origin, QirFunction, QirOp};
use std::collections::{HashMap, HashSet};

/// Words of OpenQASM 3, gates of `stdgates.inc` and built-in constants. A register with such a name
/// is an error.
const RESERVED: &[&str] = &[
    // Words
    "OPENQASM",
    "angle",
    "array",
    "barrier",
    "bit",
    "bool",
    "box",
    "break",
    "cal",
    "case",
    "complex",
    "const",
    "continue",
    "creg",
    "ctrl",
    "def",
    "default",
    "defcal",
    "defcalgrammar",
    "delay",
    "duration",
    "durationof",
    "else",
    "end",
    "extern",
    "false",
    "float",
    "for",
    "gate",
    "if",
    "im",
    "in",
    "include",
    "input",
    "int",
    "inv",
    "let",
    "measure",
    "mutable",
    "negctrl",
    "nop",
    "output",
    "pow",
    "pragma",
    "qreg",
    "qubit",
    "readonly",
    "reset",
    "return",
    "stretch",
    "switch",
    "true",
    "uint",
    "void",
    "while",
    // Gates
    "CX",
    "U",
    "ccx",
    "ch",
    "cp",
    "cphase",
    "crx",
    "cry",
    "crz",
    "cswap",
    "cu",
    "cx",
    "cy",
    "cz",
    "gphase",
    "h",
    "id",
    "p",
    "phase",
    "rx",
    "ry",
    "rz",
    "s",
    "sdg",
    "swap",
    "sx",
    "t",
    "tdg",
    "u1",
    "u2",
    "u3",
    "x",
    "y",
    "z",
    // Constants
    "euler",
    "pi",
    "tau",
];

/// Qiskit reads registers for bits with these names, but its samplers stop with an error.
const RESERVED_FOR_BITS: &[&str] = &["items", "keys", "ndim", "self", "shape", "size", "values"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Qubit,
    Bit,
}

#[derive(Debug)]
struct Register {
    kind: Kind,
    origin: Option<Origin>,
    size: usize,
    /// Empty until `name_all` has run.
    name: String,
}

impl Register {
    /// The name that the register gets if nothing else has it.
    fn wanted(&self) -> &str {
        match (&self.origin, self.kind) {
            (Some(origin), _) => &origin.name,
            (None, Kind::Qubit) => "q",
            (None, Kind::Bit) => "c",
        }
    }

    fn is_reserved(&self) -> bool {
        let name = self.wanted();
        RESERVED.contains(&name) || self.kind == Kind::Bit && RESERVED_FOR_BITS.contains(&name)
    }
}

/// The registers of a program, and the name of every qubit and bit in them.
#[derive(Debug, Default)]
pub struct Registers {
    registers: Vec<Register>,
    /// By the numbers in the IR: `data[1]`.
    qubits: HashMap<usize, String>,
    bits: HashMap<usize, String>,
}

impl Registers {
    pub fn new(func: &QirFunction) -> Self {
        let mut registers: Vec<Register> = Vec::new();
        // The register of each qubit and bit, and its place there.
        let mut places = Vec::new();
        let mut last = HashMap::new();
        for op in func.blocks[&func.entry_block].all_ops() {
            let (kind, id, origin) = match op {
                QirOp::AllocQubit { qubit, .. } => {
                    (Kind::Qubit, qubit.id(), func.qubit_origins.get(qubit))
                }
                QirOp::AllocCbit { cbit, .. } => {
                    (Kind::Bit, cbit.id(), func.cbit_origins.get(cbit))
                }
                _ => continue,
            };
            let open = last.get(&(kind == Kind::Bit)).copied();
            let index = match open.filter(|i: &usize| registers[*i].origin.as_ref() == origin) {
                Some(index) => index,
                None => {
                    registers.push(Register {
                        kind,
                        origin: origin.cloned(),
                        size: 0,
                        name: String::new(),
                    });
                    registers.len() - 1
                }
            };
            last.insert(kind == Kind::Bit, index);
            places.push((kind, id, index, registers[index].size));
            registers[index].size += 1;
        }

        name_all(&mut registers);
        let mut named = Self::default();
        for (kind, id, index, place) in places {
            let names = match kind {
                Kind::Qubit => &mut named.qubits,
                Kind::Bit => &mut named.bits,
            };
            names.insert(id, format!("{}[{}]", registers[index].name, place));
        }
        named.registers = registers;
        named
    }

    /// First the registers for qubits, then those for bits. Always with a size: Qiskit reads a bare
    /// `bit r;`, but its result is missing from the counts.
    pub fn declarations(&self) -> String {
        let of = |kind| self.registers.iter().filter(move |r| r.kind == kind);
        let qubits = of(Kind::Qubit).map(|r| format!("qubit[{}] {};\n", r.size, r.name));
        let bits = of(Kind::Bit).map(|r| format!("bit[{}] {};\n", r.size, r.name));
        qubits.chain(bits).collect()
    }

    /// What the output calls a qubit, as in `data[1]`.
    pub fn qubit(&self, id: usize) -> Result<&str, String> {
        let name = self.qubits.get(&id).map(String::as_str);
        name.ok_or_else(|| format!("Qubit q{} is used but never created", id))
    }

    pub fn bit(&self, id: usize) -> Result<&str, String> {
        let name = self.bits.get(&id).map(String::as_str);
        name.ok_or_else(|| format!("Classical bit c{} is used but never created", id))
    }

    pub fn qubit_count(&self) -> usize {
        self.qubits.len()
    }

    pub fn bit_count(&self) -> usize {
        self.bits.len()
    }
}

/// Names from the program come first: a register keeps its name if no earlier one has it. Then come
/// the numbers for the others, `anc_2` and so on, and at last the registers without a variable. So
/// a number never takes the name of a variable.
fn name_all(registers: &mut [Register]) {
    // Qiskit reads `A` as `esc_A`, so a program cannot have both.
    let read_as = |name: &str| match name.starts_with(|c: char| c.is_ascii_lowercase()) {
        true => name.to_string(),
        false => format!("esc_{}", name),
    };
    let mut taken: HashSet<String> = HashSet::new();
    let mut next: HashMap<String, usize> = HashMap::new();
    for from_program in [true, false] {
        let of_this_kind = |r: &&mut Register| r.origin.is_some() == from_program;
        for register in registers.iter_mut().filter(of_this_kind) {
            if !register.is_reserved() && taken.insert(read_as(register.wanted())) {
                register.name = register.wanted().to_string();
            }
        }
        for register in registers.iter_mut().filter(of_this_kind) {
            if !register.name.is_empty() {
                continue;
            }
            let wanted = register.wanted().to_string();
            let number = next.entry(wanted.clone()).or_insert(2);
            loop {
                let name = format!("{}_{}", wanted, number);
                *number += 1;
                if taken.insert(read_as(&name)) {
                    register.name = name;
                    break;
                }
            }
        }
    }
}
