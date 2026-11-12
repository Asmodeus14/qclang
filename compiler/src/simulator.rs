// compiler/src/simulator.rs - experimental dense statevector simulator
//
// Executes the `main` function of a QIR module on a dense statevector
// (2^n amplitudes, so practical only for small n). Measurements sample
// outcomes with `rand` and collapse the state. Used by `qclang run --simulate`.
use crate::qir::{BitState, QirGate, QirModule, QirOp, QirValue};
use num_complex::Complex;
use rand::Rng;
use std::f64::consts::{PI, SQRT_2};

pub struct Simulator {
    state: Vec<Complex<f64>>,
    num_qubits: usize,
    /// Classical bits written by measurements during the last execution.
    cbits: Vec<u8>,
}

/// Run `module` `shots` times on fresh simulators and count the outcomes.
///
/// Keys are classical-register bit strings in Qiskit's order: `c[n-1]...c[0]`
/// (classical bit 0 is the rightmost character).
pub fn sample(
    module: &QirModule,
    shots: usize,
) -> Result<std::collections::BTreeMap<String, usize>, String> {
    let ncbits = module
        .functions
        .iter()
        .flat_map(|f| f.blocks.values())
        .flat_map(|b| b.ops.iter())
        .filter_map(|op| match op {
            QirOp::AllocCbit { cbit, .. } => Some(cbit.0 + 1),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    if ncbits == 0 {
        return Err("The program has no measurements, so there is nothing to sample".to_string());
    }
    let mut counts = std::collections::BTreeMap::new();
    for _ in 0..shots {
        let mut sim = Simulator::new();
        sim.cbits = vec![0; ncbits];
        sim.execute(module)?;
        let key: String = sim
            .cbits
            .iter()
            .rev()
            .map(|b| if *b == 1 { '1' } else { '0' })
            .collect();
        *counts.entry(key).or_insert(0) += 1;
    }
    Ok(counts)
}

impl Simulator {
    pub fn new() -> Self {
        Self {
            state: vec![Complex::new(1.0, 0.0)],
            num_qubits: 0,
            cbits: Vec::new(),
        }
    }

    pub fn execute(&mut self, module: &QirModule) -> Result<String, String> {
        let mut output = String::new();
        output.push_str("Simulation Log:\n");

        if let Some(func) = module.functions.iter().find(|f| f.name == "main") {
            // FIX: Use Control Flow Graph traversal
            let mut current_block_id = func.entry_block;
            let mut steps = 0;
            const MAX_STEPS: usize = 10000; // Guard against infinite loops

            loop {
                if steps > MAX_STEPS {
                    return Err(
                        "Simulation exceeded max steps (infinite loop detection)".to_string()
                    );
                }
                steps += 1;

                let block = func
                    .blocks
                    .get(&current_block_id)
                    .ok_or_else(|| format!("Invalid block ID: {:?}", current_block_id))?;

                let mut jumped = false;

                for op in &block.ops {
                    match op {
                        QirOp::AllocQubit { init_state, .. } => {
                            self.allocate_qubit();
                            if let Some(BitState::One) = init_state {
                                self.apply_x(self.num_qubits - 1);
                            }
                        }
                        QirOp::ApplyGate { gate, args, .. } => {
                            // FIX: Correct borrowing for arguments
                            self.apply_gate(gate, args)?;
                        }
                        QirOp::Measure { qubit, cbit } => {
                            let result = self.measure(qubit.0);
                            if cbit.0 >= self.cbits.len() {
                                self.cbits.resize(cbit.0 + 1, 0);
                            }
                            self.cbits[cbit.0] = result;
                            output.push_str(&format!("  MEASURE q[{}] -> {}\n", qubit.0, result));
                        }
                        // --- Control Flow Handling ---
                        QirOp::Jump { target } => {
                            current_block_id = *target;
                            jumped = true;
                            break; // Stop processing this block, move to next
                        }
                        QirOp::Branch {
                            cond: _,
                            then_block,
                            else_block: _,
                        } => {
                            // Simplified: Always take 'then' branch for now (ignoring condition)
                            // In a full implementation, you'd check the 'cond' variable value
                            current_block_id = *then_block;
                            jumped = true;
                            break;
                        }
                        QirOp::Return { .. } => {
                            output.push_str("End of Simulation.\n");
                            return Ok(output);
                        }
                        _ => {}
                    }
                }

                // Implicit return if block ends with no jump
                if !jumped {
                    break;
                }
            }
        } else {
            return Err("No 'main' function found.".to_string());
        }

        output.push_str("End of Simulation.\n");
        Ok(output)
    }

    fn allocate_qubit(&mut self) {
        let old_len = self.state.len();
        let new_len = old_len * 2;
        let mut new_state = vec![Complex::new(0.0, 0.0); new_len];
        new_state[..old_len].copy_from_slice(&self.state);
        self.state = new_state;
        self.num_qubits += 1;
    }

    fn apply_gate(&mut self, gate: &QirGate, args: &[QirValue]) -> Result<(), String> {
        let mut qs = Vec::new();
        for arg in args {
            match arg {
                QirValue::Qubit(q) if q.0 < self.num_qubits => qs.push(q.0),
                other => return Err(format!("Invalid gate operand {:?}", other)),
            }
        }
        if qs.len() != gate.arity() {
            return Err(format!(
                "Gate {:?} expects {} operand(s), got {}",
                gate,
                gate.arity(),
                qs.len()
            ));
        }
        let i = Complex::new(0.0, 1.0);
        let one = Complex::new(1.0, 0.0);
        let zero = Complex::new(0.0, 0.0);
        let phase = |theta: f64| Complex::from_polar(1.0, theta);
        match gate {
            QirGate::H => self.apply_h(qs[0]),
            QirGate::X => self.apply_x(qs[0]),
            QirGate::Y => self.apply_1q(qs[0], [[zero, -i], [i, zero]]),
            QirGate::Z => self.apply_1q(qs[0], [[one, zero], [zero, -one]]),
            QirGate::S => self.apply_1q(qs[0], [[one, zero], [zero, i]]),
            QirGate::Sdg => self.apply_1q(qs[0], [[one, zero], [zero, -i]]),
            QirGate::T => self.apply_1q(qs[0], [[one, zero], [zero, phase(PI / 4.0)]]),
            QirGate::Tdg => self.apply_1q(qs[0], [[one, zero], [zero, phase(-PI / 4.0)]]),
            QirGate::RX(t) => {
                let (c, s) = ((t / 2.0).cos(), (t / 2.0).sin());
                self.apply_1q(qs[0], [[one * c, -i * s], [-i * s, one * c]])
            }
            QirGate::RY(t) => {
                let (c, s) = ((t / 2.0).cos(), (t / 2.0).sin());
                self.apply_1q(qs[0], [[one * c, -one * s], [one * s, one * c]])
            }
            QirGate::RZ(t) => {
                self.apply_1q(qs[0], [[phase(-t / 2.0), zero], [zero, phase(t / 2.0)]])
            }
            QirGate::CNOT => self.apply_cx(qs[0], qs[1]),
            QirGate::SWAP => {
                self.apply_cx(qs[0], qs[1]);
                self.apply_cx(qs[1], qs[0]);
                self.apply_cx(qs[0], qs[1]);
            }
            _ => return Err(format!("Simulator doesn't support gate {:?} yet", gate)),
        }
        Ok(())
    }

    /// Apply a 2x2 unitary `m` (row-major) to qubit `target`.
    fn apply_1q(&mut self, target: usize, m: [[Complex<f64>; 2]; 2]) {
        let bit = 1 << target;
        for idx in 0..self.state.len() {
            if idx & bit == 0 {
                let a = self.state[idx];
                let b = self.state[idx | bit];
                self.state[idx] = m[0][0] * a + m[0][1] * b;
                self.state[idx | bit] = m[1][0] * a + m[1][1] * b;
            }
        }
    }

    /// The current statevector (little-endian: qubit k is bit k of the index).
    pub fn state(&self) -> &[Complex<f64>] {
        &self.state
    }

    // --- Math Kernels ---

    fn apply_h(&mut self, target: usize) {
        let size = self.state.len();
        let mut new_state = self.state.clone();
        for i in 0..size {
            if (i & (1 << target)) == 0 {
                let j = i | (1 << target);
                let a = self.state[i];
                let b = self.state[j];
                new_state[i] = (a + b) / SQRT_2;
                new_state[j] = (a - b) / SQRT_2;
            }
        }
        self.state = new_state;
    }

    fn apply_x(&mut self, target: usize) {
        let size = self.state.len();
        let mut new_state = vec![Complex::new(0.0, 0.0); size];
        for i in 0..size {
            let j = i ^ (1 << target);
            new_state[j] = self.state[i];
        }
        self.state = new_state;
    }

    fn apply_cx(&mut self, control: usize, target: usize) {
        let size = self.state.len();
        let mut new_state = self.state.clone();
        for i in 0..size {
            if (i & (1 << control)) != 0 {
                let j = i ^ (1 << target);
                if i < j {
                    new_state.swap(i, j);
                }
            }
        }
        self.state = new_state;
    }

    fn measure(&mut self, target: usize) -> u8 {
        let mut prob_one = 0.0;
        for i in 0..self.state.len() {
            if (i & (1 << target)) != 0 {
                prob_one += self.state[i].norm_sqr();
            }
        }

        let mut rng = rand::thread_rng();
        let result = if rng.gen::<f64>() < prob_one { 1 } else { 0 };

        let prob = if result == 1 {
            prob_one
        } else {
            1.0 - prob_one
        };
        if prob > 0.0 {
            let norm = 1.0 / prob.sqrt();
            for i in 0..self.state.len() {
                let bit_is_set = (i & (1 << target)) != 0;
                let bit_val = if bit_is_set { 1 } else { 0 };
                if bit_val == result {
                    self.state[i] *= norm;
                } else {
                    self.state[i] = Complex::new(0.0, 0.0);
                }
            }
        }
        result
    }
}

impl Default for Simulator {
    fn default() -> Self {
        Self::new()
    }
}
