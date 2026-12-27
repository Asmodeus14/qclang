//! What a QCLang program does, computed **exactly** — no sampling, no RNG, no noise model.
//!
//! ## Why this exists next to `simulator.rs`
//!
//! [`crate::simulator`] plays one random shot at a time, so it can only estimate. This module works
//! with the amplitudes themselves, and uses plain `f64` without dependencies.
//!
//! ## Two ways to use it
//!
//! [`simulate`] follows every measurement result that can occur. Each one becomes a [`Branch`] with
//! its classical bits, its probability and the quantum state that is left, and an `if` on a measured
//! bit runs the right side in each branch. There are two kinds of question to ask afterwards:
//!
//! * [`check_every_branch`]: does something hold *whatever* the measurements gave? Exact states are
//!   checked this way, with [`Branch::is_state`].
//! * [`probabilities`]: how likely is each result, added up over all branches? A 50/50 measurement is
//!   only 50/50 in total. Within one branch it already has a value.
//!
//! [`evaluate`] is the older, simpler path for the circuit viewer. It runs the gates of a flat
//! circuit and reads the probabilities at the end. That is exact as long as no measured bit decides
//! about a gate, and [`flatten`](crate::program::flatten) refuses circuits where one does.
//!
//! ## Why many measurements stay affordable
//!
//! A measured qubit cannot be used again in QCLang, so it is dropped from the state. A measurement
//! turns one state into at most two that are half as large, and the number of amplitudes never grows.
//! The worst case is a million branches of one amplitude each. It takes about a second and 200 MB,
//! most of it for the lists of bits.
//!
//! ## What it deliberately does not report
//!
//! **Fidelity.** There is no noise model anywhere in this compiler — no depolarising channel, no
//! gate-error rates, no decoherence. An ideal statevector has fidelity 1 against itself by
//! construction, so any number other than 1.000 would have to be invented. A viewer that wants a
//! fidelity figure needs a noise model first.

use crate::program::{Flattened, Step};
use crate::qir::{BitState, QirBlock, QirFunction, QirGate, QirModule, QirOp, QirValue, SourceLoc};
use std::fmt;

/// Above this the statevector stops fitting in a sensible amount of memory (2^20 amplitudes is
/// 16 MB) and, more to the point, no circuit that large has a readable picture. Reported as an
/// error so the caller can say why rather than hang.
pub const MAX_QUBITS: usize = 20;

/// The most amplitudes [`simulate`] keeps at once, counted over all branches.
pub const MAX_AMPLITUDES: usize = 1 << MAX_QUBITS;

/// The most amplitudes [`simulate`] changes in total, so that a build cannot hang on a promise.
/// This is 1000 gates on 20 qubits, and takes a few seconds.
pub const MAX_STEPS: usize = 1 << 30;

/// A measurement result less likely than this is rounding noise and cannot occur. Rounding leaves
/// amplitudes far below 1e-10, while `RX(0.000001, q)` still gives 1 with probability 2.5e-13.
const IMPOSSIBLE: f64 = 1e-20;

/// Two states are the same if they are closer than this. See [`Branch::distance`].
pub const TOLERANCE: f64 = 1e-9;

/// One complex amplitude. A two-field struct rather than `num_complex::Complex<f64>` so this module
/// carries no dependency and compiles into the on-device app.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Amplitude {
    pub re: f64,
    pub im: f64,
}

use Amplitude as C;

impl Amplitude {
    pub const ZERO: C = C { re: 0.0, im: 0.0 };
    pub const ONE: C = C { re: 1.0, im: 0.0 };
    pub(crate) fn add(self, o: C) -> C {
        C {
            re: self.re + o.re,
            im: self.im + o.im,
        }
    }
    pub(crate) fn mul(self, o: C) -> C {
        C {
            re: self.re * o.re - self.im * o.im,
            im: self.re * o.im + self.im * o.re,
        }
    }
    /// The square of its size: how likely its result is.
    pub fn norm_sqr(self) -> f64 {
        self.re * self.re + self.im * self.im
    }
    pub(crate) fn conj(self) -> C {
        C {
            re: self.re,
            im: -self.im,
        }
    }
    pub(crate) fn scale(self, by: f64) -> C {
        C {
            re: self.re * by,
            im: self.im * by,
        }
    }
}

/// Why a program could not be simulated, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct SimError {
    pub message: String,
    pub loc: Option<SourceLoc>,
    /// The program is fine, but above [`MAX_AMPLITUDES`] or [`MAX_STEPS`].
    pub too_large: bool,
}

impl fmt::Display for SimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.loc {
            Some(loc) => write!(f, "line {}: {}", loc, self.message),
            None => f.write_str(&self.message),
        }
    }
}

/// One way in which the measurements of a program can turn out.
#[derive(Clone, Debug)]
pub struct Branch {
    /// The classical bits at the end. A bit that was not measured is `false`.
    pub bits: Vec<bool>,
    /// How likely this branch is.
    pub probability: f64,
    /// The qubits that were not measured. `qubits[k]` is bit `k` of an index into the state.
    qubits: Vec<usize>,
    /// The state of those qubits, with length 1. Its global phase is kept.
    state: Vec<C>,
}

/// Where a result is read from in [`probabilities`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wire {
    /// A classical bit, by its number in the output.
    Bit(usize),
    /// A qubit that was not measured, as if it were measured now.
    Qubit(usize),
}

/// A branch that did not pass a check.
#[derive(Clone, Debug, PartialEq)]
pub struct FailedBranch {
    pub bits: Vec<bool>,
    pub probability: f64,
    pub reason: String,
}

/// Run `main` and return every branch that can occur, ordered by classical bits.
///
/// The module must have passed the IR verifier. Simulate it before the optimizer runs: `-O` keeps
/// the measurement results, but it removes gates on qubits that are never measured. Two branches can
/// have the same bits, if a later measurement was stored in the same bit as an earlier one.
pub fn simulate(module: &QirModule) -> Result<Vec<Branch>, SimError> {
    simulate_within(module, MAX_STEPS)
}

fn simulate_within(module: &QirModule, max_steps: usize) -> Result<Vec<Branch>, SimError> {
    let general = |message: String| SimError {
        message,
        loc: None,
        too_large: false,
    };
    let func = module
        .functions
        .iter()
        .find(|f| f.name == "main")
        .ok_or_else(|| general("there is no `main` function to simulate".into()))?;
    let entry = &func.blocks[&func.entry_block];
    let bits = entry
        .all_ops()
        .iter()
        .filter_map(|op| match op {
            QirOp::AllocCbit { cbit, .. }
            | QirOp::Measure { cbit, .. }
            | QirOp::If { cbit, .. } => Some(cbit.0 + 1),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let start = Branch {
        bits: vec![false; bits],
        probability: 1.0,
        qubits: Vec::new(),
        state: vec![C::ONE],
    };
    let mut run = Run {
        func,
        amplitudes: 1,
        steps: 0,
        max_steps,
    };
    let mut branches = run.block(entry, vec![start])?;
    branches.sort_by(|a, b| a.bits.cmp(&b.bits));

    // A bug here could lose a branch, and every check would then pass without it.
    let total: f64 = branches.iter().map(|b| b.probability).sum();
    if (total - 1.0).abs() < TOLERANCE {
        Ok(branches)
    } else {
        Err(general(format!(
            "internal error: the probabilities of all branches add up to {} instead of 1",
            total
        )))
    }
}

struct Run<'a> {
    func: &'a QirFunction,
    /// Amplitudes in use, over all branches.
    amplitudes: usize,
    /// Amplitudes changed so far.
    steps: usize,
    max_steps: usize,
}

impl Run<'_> {
    fn block(
        &mut self,
        block: &QirBlock,
        mut branches: Vec<Branch>,
    ) -> Result<Vec<Branch>, SimError> {
        let func = self.func;
        for (i, op) in block.ops.iter().enumerate() {
            let fail = |message: String| SimError {
                message,
                loc: block.loc(i),
                too_large: false,
            };
            let too_large = |needs: String| SimError {
                too_large: true,
                ..fail(format!("too large to simulate exactly: {}", needs))
            };
            let size: usize = branches.iter().map(|b| b.state.len()).sum();
            self.steps += size;
            if self.steps > self.max_steps {
                return Err(too_large(format!(
                    "the circuit changes more than {} amplitudes",
                    self.max_steps
                )));
            }
            let position = |branch: &Branch, qubit: &crate::qir::QubitId| {
                branch.position(qubit.0).ok_or_else(|| {
                    fail(format!(
                        "qubit {} has no state here, because it was measured or never created",
                        func.describe_qubit(*qubit)
                    ))
                })
            };
            match op {
                QirOp::AllocQubit { qubit, init_state } => {
                    let one = match init_state {
                        None | Some(BitState::Zero) => false,
                        Some(BitState::One) => true,
                        Some(other) => {
                            return Err(fail(format!("a qubit cannot start as {:?}", other)))
                        }
                    };
                    if self.amplitudes + size > MAX_AMPLITUDES {
                        let most = branches.iter().map(|b| b.qubits.len()).max().unwrap_or(0);
                        return Err(too_large(format!(
                            "{} qubits in {} need {} amplitudes (limit {})",
                            most + 1,
                            match branches.len() {
                                1 => "1 branch".to_string(),
                                n => format!("{} branches", n),
                            },
                            self.amplitudes + size,
                            MAX_AMPLITUDES
                        )));
                    }
                    self.amplitudes += size;
                    for branch in &mut branches {
                        branch.allocate(qubit.0, one);
                    }
                }
                QirOp::ApplyGate { gate, args, .. } => {
                    for branch in &mut branches {
                        let mut targets = Vec::with_capacity(args.len());
                        for arg in args {
                            match arg {
                                QirValue::Qubit(q) => targets.push(position(branch, q)?),
                                other => return Err(fail(format!("{:?} is not a qubit", other))),
                            }
                        }
                        if targets.len() != gate.arity() {
                            return Err(fail(format!(
                                "{} takes {} qubit(s), not {}",
                                gate.to_qasm_name(),
                                gate.arity(),
                                targets.len()
                            )));
                        }
                        apply(&mut branch.state, gate, &targets).map_err(fail)?;
                    }
                }
                QirOp::Measure { qubit, cbit } => {
                    let mut after = Vec::with_capacity(branches.len());
                    for branch in branches {
                        let target = position(&branch, qubit)?;
                        self.amplitudes -= branch.state.len();
                        for half in branch.measure(target, cbit.0) {
                            self.amplitudes += half.state.len();
                            after.push(half);
                        }
                    }
                    branches = after;
                }
                QirOp::If {
                    cbit,
                    value,
                    then_block,
                    else_block,
                } => {
                    let (yes, no) = branches
                        .into_iter()
                        .partition(|branch| branch.bits[cbit.0] == *value);
                    branches = self.block(then_block, yes)?;
                    branches.extend(self.block(else_block, no)?);
                }
                QirOp::AllocCbit { .. } | QirOp::Comment(_) => {}
                QirOp::Return { .. } => break,
                other => {
                    return Err(fail(format!("cannot simulate the operation {:?}", other)));
                }
            }
        }
        Ok(branches)
    }
}

impl Branch {
    /// The qubits that were not measured, in ascending order, and their state with length 1. In a
    /// label, the first of these qubits is the digit on the left.
    pub fn remaining(&self) -> (Vec<usize>, Vec<Amplitude>) {
        let mut order: Vec<usize> = (0..self.qubits.len()).collect();
        order.sort_unstable_by_key(|place| self.qubits[*place]);
        let state = (0..self.state.len()).map(|label| self.state[spread(label, &order)]);
        let state = state.collect();
        (order.iter().map(|k| self.qubits[*k]).collect(), state)
    }

    fn position(&self, qubit: usize) -> Option<usize> {
        self.qubits.iter().position(|q| *q == qubit)
    }

    fn allocate(&mut self, qubit: usize, one: bool) {
        let zeros = vec![C::ZERO; self.state.len()];
        if one {
            let state = std::mem::replace(&mut self.state, zeros);
            self.state.extend(state);
        } else {
            self.state.extend(zeros);
        }
        self.qubits.push(qubit);
    }

    /// Measure the qubit at bit `target` of the state into `cbit`: one branch per possible result.
    fn measure(self, target: usize, cbit: usize) -> Vec<Branch> {
        let below = (1usize << target) - 1;
        let mut out = Vec::with_capacity(2);
        for one in [false, true] {
            let half: Vec<C> = (0..self.state.len() / 2)
                .map(|i| self.state[(i & !below) << 1 | (one as usize) << target | (i & below)])
                .collect();
            let p: f64 = half.iter().map(|a| a.norm_sqr()).sum();
            if p < IMPOSSIBLE {
                continue;
            }
            let mut bits = self.bits.clone();
            bits[cbit] = one;
            let mut qubits = self.qubits.clone();
            qubits.remove(target);
            out.push(Branch {
                bits,
                probability: self.probability * p,
                qubits,
                state: half.iter().map(|a| a.scale(1.0 / p.sqrt())).collect(),
            });
        }
        out
    }

    /// How far `qubits` are from being in the state `target`, from 0 (the same) to 1.
    ///
    /// `target` has length 1 and uses the order of the labels: the first qubit is the leftmost
    /// digit, so for `[a, b]` the amplitude of `|01>` (`a` is 0, `b` is 1) is `target[0b01]`.
    ///
    /// The global phase is ignored. Other qubits do not matter unless `qubits` are entangled with
    /// them: then they have no state of their own, and the distance is not 0 for any `target`.
    pub fn distance(&self, qubits: &[usize], target: &[Amplitude]) -> Result<f64, String> {
        if target.len() != 1usize << qubits.len() {
            return Err(format!(
                "a state of {} qubit(s) has {} amplitudes, not {}",
                qubits.len(),
                1usize << qubits.len(),
                target.len()
            ));
        }
        let length: f64 = target.iter().map(|a| a.norm_sqr()).sum();
        if (length - 1.0).abs() > TOLERANCE {
            return Err(format!("the expected state has length {}, not 1", length));
        }
        let mut places = Vec::with_capacity(qubits.len());
        for q in qubits {
            places.push(self.position(*q).ok_or_else(|| no_state(*q))?);
        }
        // Where each amplitude of `target` is found, if all other qubits are 0.
        let offsets: Vec<usize> = (0..target.len())
            .map(|label| spread(label, &places))
            .collect();
        let mask = spread(target.len() - 1, &places);

        // The part of the state that is not `target`, for each value of the other qubits. Adding up
        // what is left over is precise. 1 minus the overlap would lose half of the digits.
        let mut rest = 0.0;
        for others in (0..self.state.len()).filter(|i| i & mask == 0) {
            let overlap = offsets.iter().zip(target).fold(C::ZERO, |sum, (o, t)| {
                sum.add(t.conj().mul(self.state[others | o]))
            });
            for (o, t) in offsets.iter().zip(target) {
                let expected = overlap.mul(*t).scale(-1.0);
                rest += self.state[others | o].add(expected).norm_sqr();
            }
        }
        Ok(rest.sqrt())
    }

    /// Whether `qubits` are in the state `target`, up to a global phase. See [`Branch::distance`].
    pub fn is_state(&self, qubits: &[usize], target: &[Amplitude]) -> Result<bool, String> {
        Ok(self.distance(qubits, target)? < TOLERANCE)
    }

    /// The states that `qubits` have for each possible state of all other qubits, with the global
    /// phase. The squares of all amplitudes together add up to the probability of the branch.
    ///
    /// There is a single one if `qubits` are not entangled with others and the others are in a
    /// basis state, and always if `qubits` are all there is.
    pub fn parts(&self, qubits: &[usize]) -> Result<Vec<Vec<Amplitude>>, String> {
        let mut places = Vec::with_capacity(qubits.len());
        for q in qubits {
            places.push(self.position(*q).ok_or_else(|| no_state(*q))?);
        }
        let offsets: Vec<usize> = (0..1usize << qubits.len())
            .map(|label| spread(label, &places))
            .collect();
        let mask = offsets[offsets.len() - 1];
        let scale = self.probability.sqrt();
        Ok((0..self.state.len())
            .filter(|others| others & mask == 0)
            .map(|others| -> Vec<C> {
                offsets
                    .iter()
                    .map(|o| self.state[others | o].scale(scale))
                    .collect()
            })
            .filter(|part| part.iter().map(|a| a.norm_sqr()).sum::<f64>() >= IMPOSSIBLE)
            .collect())
    }
}

fn no_state(qubit: usize) -> String {
    format!(
        "qubit q{} has no state at the end, because it was measured or never created",
        qubit
    )
}

/// The state index in which the qubit at `places[k]` has digit `k` of `label`, counted from the left.
fn spread(label: usize, places: &[usize]) -> usize {
    let last = places.len();
    places.iter().enumerate().fold(0, |index, (k, place)| {
        index | (label >> (last - 1 - k) & 1) << place
    })
}

/// Run `check` on every branch, and return the ones that fail.
pub fn check_every_branch(
    branches: &[Branch],
    check: impl Fn(&Branch) -> Result<(), String>,
) -> Result<(), Vec<FailedBranch>> {
    let failed: Vec<FailedBranch> = branches
        .iter()
        .filter_map(|branch| {
            let reason = check(branch).err()?;
            Some(FailedBranch {
                bits: branch.bits.clone(),
                probability: branch.probability,
                reason,
            })
        })
        .collect();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed)
    }
}

/// The probability of each result on `wires`, added up over all branches.
///
/// `result[i]` belongs to the label whose leftmost digit is `wires[0]`, as in [`Distribution`].
pub fn probabilities(branches: &[Branch], wires: &[Wire]) -> Result<Vec<f64>, String> {
    if wires.len() > MAX_QUBITS {
        return Err(format!(
            "cannot list the results of {} wires (limit {})",
            wires.len(),
            MAX_QUBITS
        ));
    }
    let mut out = vec![0.0; 1usize << wires.len()];
    for branch in branches {
        let mut fixed = 0usize;
        let mut read = Vec::new();
        for (k, wire) in wires.iter().enumerate() {
            let digit = 1usize << (wires.len() - 1 - k);
            match wire {
                Wire::Bit(bit) => match branch.bits.get(*bit) {
                    Some(one) => fixed |= if *one { digit } else { 0 },
                    None => return Err(format!("there is no classical bit c{}", bit)),
                },
                Wire::Qubit(q) => {
                    read.push((branch.position(*q).ok_or_else(|| no_state(*q))?, digit))
                }
            }
        }
        for (index, amplitude) in branch.state.iter().enumerate() {
            let label = read.iter().fold(fixed, |label, (place, digit)| {
                label | if index >> place & 1 == 1 { *digit } else { 0 }
            });
            out[label] += branch.probability * amplitude.norm_sqr();
        }
    }
    Ok(out)
}

/// The exact distribution over the measured qubits.
#[derive(Clone, Debug, PartialEq)]
pub struct Distribution {
    /// The qubits that were measured, in **ascending wire order** — not in the order the
    /// measurements appear in the program. A basis-state label is read left to right as wire 0
    /// first, so that it lines up with the circuit drawn above it, top wire at the top.
    ///
    /// ⚠️ This is the opposite of Qiskit's convention, which prints the highest-index qubit first.
    /// Matching the diagram was judged more valuable than matching another tool, since the two are
    /// side by side on screen and only one of them can be right.
    pub measured: Vec<usize>,
    /// `probs[i]` is the probability of the outcome whose bit `k` (counting from the **left** of the
    /// label) is `measured[k]`'s result. Length `1 << measured.len()`.
    pub probs: Vec<f64>,
    /// The program can execute more than one circuit and this is the distribution of the one that
    /// was drawn. Set from [`Flattened::branched`].
    pub branched: bool,
}

impl Distribution {
    /// The label the design prints for outcome `i`, e.g. `|01>`.
    ///
    /// ASCII `>` rather than the ket's `⟩` (U+27E9) on purpose: `|0>` is QCLang's own literal
    /// syntax — it is what the source file three inches to the left actually says — and JetBrains
    /// Mono has no angle-bracket ket to fall back on anyway.
    pub fn label(&self, i: usize) -> String {
        let n = self.measured.len();
        let mut s = String::with_capacity(n + 2);
        s.push('|');
        for k in 0..n {
            s.push(if i >> (n - 1 - k) & 1 == 1 { '1' } else { '0' });
        }
        s.push('>');
        s
    }

    /// Outcomes sorted by descending probability, as `(index, p)`. Long tails of impossible states
    /// are the norm — a 4-qubit circuit has 16 rows and usually two of them matter.
    pub fn ranked(&self) -> Vec<(usize, f64)> {
        let mut v: Vec<(usize, f64)> = self.probs.iter().copied().enumerate().collect();
        v.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(core::cmp::Ordering::Equal)
                .then(a.0.cmp(&b.0))
        });
        v
    }
}

/// Evolve `flat` from |0…0> and return the exact distribution over its measured qubits.
///
/// `Err` carries a sentence fit to put on screen. Every failure here is a real limitation of this
/// evaluator or of the IR, and saying which one is the whole value of returning an error instead of
/// a plausible-looking number.
pub fn evaluate(flat: &Flattened) -> Result<Distribution, String> {
    if flat.reset {
        return Err(
            "this program resets a qubit, which collapses the state — no exact distribution".into(),
        );
    }
    if flat.qubits > MAX_QUBITS {
        return Err(format!(
            "{} qubits is too many to evaluate exactly (limit {})",
            flat.qubits, MAX_QUBITS
        ));
    }

    let n = flat.qubits;
    let mut state = vec![C::ZERO; 1usize << n];
    // Start from the basis state the program PREPARES, not from |0…0>. `qubit a = |1>;` is a real
    // instruction — the QASM backend emits an `x q[0];` for it — so evolving from |0…0> would
    // compute the distribution of a different program while still summing to 1.
    let start = flat
        .init
        .iter()
        .enumerate()
        .fold(0usize, |b, (q, &one)| if one { b | 1 << q } else { b });
    state[start] = C::ONE;

    for step in &flat.steps {
        if let Step::Gate { gate, qubits } = step {
            apply(&mut state, gate, qubits)?;
        }
    }

    // Measured qubits, de-duplicated and in wire order. Measuring the same qubit twice is legal and
    // yields the same bit both times, so it contributes one column, not two.
    let mut measured: Vec<usize> = flat
        .steps
        .iter()
        .filter_map(|s| match s {
            Step::Measure { qubit, .. } => Some(*qubit),
            _ => None,
        })
        .collect();
    measured.sort_unstable();
    measured.dedup();

    let m = measured.len();
    let mut probs = vec![0.0f64; 1usize << m];
    for (basis, amp) in state.iter().enumerate() {
        let p = amp.norm_sqr();
        if p == 0.0 {
            continue;
        }
        // Project the full basis index onto just the measured wires, most significant bit first so
        // the label reads wire 0, wire 1, ... left to right.
        let mut out = 0usize;
        for (k, &q) in measured.iter().enumerate() {
            if basis >> q & 1 == 1 {
                out |= 1 << (m - 1 - k);
            }
        }
        probs[out] += p;
    }

    Ok(Distribution {
        measured,
        probs,
        branched: flat.branched,
    })
}

/// Apply one gate in place.
fn apply(state: &mut [C], gate: &QirGate, qubits: &[usize]) -> Result<(), String> {
    // Single-qubit unitaries are all the same loop over disjoint index pairs, differing only in the
    // 2x2 matrix — writing that loop once is what keeps a sign error from living in only one gate.
    // Their controlled versions use the same matrices, for the pairs where the control is 1.
    let one = |m: [C; 4], t: usize, state: &mut [C]| unitary::<false>(state, 0, t, m);
    let controlled = |m: [C; 4], state: &mut [C]| unitary::<true>(state, qubits[0], qubits[1], m);
    let r = |v: f64| C { re: v, im: 0.0 };
    let im = |v: f64| C { re: 0.0, im: v };
    const ISQRT2: f64 = core::f64::consts::FRAC_1_SQRT_2;
    let hadamard = [r(ISQRT2), r(ISQRT2), r(ISQRT2), r(-ISQRT2)];
    let pauli_y = [C::ZERO, im(-1.0), im(1.0), C::ZERO];
    let pauli_z = [C::ONE, C::ZERO, C::ZERO, r(-1.0)];
    let phase = |angle: f64| {
        let (s, c) = angle.sin_cos();
        [C::ONE, C::ZERO, C::ZERO, C { re: c, im: s }]
    };
    let rx = |angle: f64| {
        let (s, c) = (angle / 2.0).sin_cos();
        [r(c), im(-s), im(-s), r(c)]
    };
    let ry = |angle: f64| {
        let (s, c) = (angle / 2.0).sin_cos();
        [r(c), r(-s), r(s), r(c)]
    };
    let rz = |angle: f64| {
        let (s, c) = (angle / 2.0).sin_cos();
        [C { re: c, im: -s }, C::ZERO, C::ZERO, C { re: c, im: s }]
    };

    match gate {
        QirGate::H => one(hadamard, qubits[0], state),
        QirGate::X => one([C::ZERO, C::ONE, C::ONE, C::ZERO], qubits[0], state),
        QirGate::Y => one(pauli_y, qubits[0], state),
        QirGate::Z => one(pauli_z, qubits[0], state),
        QirGate::S => one([C::ONE, C::ZERO, C::ZERO, im(1.0)], qubits[0], state),
        QirGate::Sdg => one([C::ONE, C::ZERO, C::ZERO, im(-1.0)], qubits[0], state),
        QirGate::T => one(
            [
                C::ONE,
                C::ZERO,
                C::ZERO,
                C {
                    re: ISQRT2,
                    im: ISQRT2,
                },
            ],
            qubits[0],
            state,
        ),
        QirGate::Tdg => one(
            [
                C::ONE,
                C::ZERO,
                C::ZERO,
                C {
                    re: ISQRT2,
                    im: -ISQRT2,
                },
            ],
            qubits[0],
            state,
        ),
        QirGate::P(angle) => one(phase(*angle), qubits[0], state),
        QirGate::SX => {
            let (a, b) = (C { re: 0.5, im: 0.5 }, C { re: 0.5, im: -0.5 });
            one([a, b, b, a], qubits[0], state)
        }
        QirGate::CNOT => controlled_x(state, qubits[0], qubits[1]),
        QirGate::CY => controlled(pauli_y, state),
        QirGate::CZ => controlled(pauli_z, state),
        QirGate::CH => controlled(hadamard, state),
        QirGate::CP(angle) => controlled(phase(*angle), state),
        QirGate::CRX(angle) => controlled(rx(*angle), state),
        QirGate::CRY(angle) => controlled(ry(*angle), state),
        QirGate::CRZ(angle) => controlled(rz(*angle), state),
        QirGate::Toffoli => {
            for i in 0..state.len() {
                if i >> qubits[0] & 1 == 1 && i >> qubits[1] & 1 == 1 && i >> qubits[2] & 1 == 0 {
                    state.swap(i, i | 1 << qubits[2]);
                }
            }
        }
        QirGate::SWAP => {
            let (a, b) = (qubits[0], qubits[1]);
            for i in 0..state.len() {
                if i >> a & 1 == 1 && i >> b & 1 == 0 {
                    state.swap(i, (i & !(1 << a)) | 1 << b);
                }
            }
        }
        QirGate::Fredkin => {
            let (c, a, b) = (qubits[0], qubits[1], qubits[2]);
            for i in 0..state.len() {
                if i >> c & 1 == 1 && i >> a & 1 == 1 && i >> b & 1 == 0 {
                    state.swap(i, (i & !(1 << a)) | 1 << b);
                }
            }
        }
        QirGate::RX(angle) => one(rx(*angle), qubits[0], state),
        QirGate::RY(angle) => one(ry(*angle), qubits[0], state),
        QirGate::RZ(angle) => one(rz(*angle), qubits[0], state),
        // Nothing in the language produces this gate.
        QirGate::U3(..) => return Err("the gate `u3` cannot be simulated".to_string()),
        QirGate::Custom { name, .. } => {
            return Err(format!(
                "the custom gate `{}` has no definition this evaluator can apply",
                name
            ))
        }
    }
    Ok(())
}

/// Apply the matrix `m` to `target`: everywhere, or if `CONTROLLED` only where `control` is 1.
fn unitary<const CONTROLLED: bool>(state: &mut [C], control: usize, target: usize, m: [C; 4]) {
    for i in 0..state.len() {
        if i >> target & 1 != 0 || CONTROLLED && i >> control & 1 == 0 {
            continue;
        }
        let j = i | 1 << target;
        let (a, b) = (state[i], state[j]);
        state[i] = m[0].mul(a).add(m[1].mul(b));
        state[j] = m[2].mul(a).add(m[3].mul(b));
    }
}

fn controlled_x(state: &mut [C], control: usize, target: usize) {
    for i in 0..state.len() {
        if i >> control & 1 == 1 && i >> target & 1 == 0 {
            state.swap(i, i | 1 << target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::flatten;
    use crate::Compiler;

    fn dist(src: &str) -> Distribution {
        let res = Compiler::compile_with_stats(src, true).expect("the fixture must compile");
        let flat = flatten(&res.ir).expect("the fixture must flatten");
        evaluate(&flat).expect("the fixture must evaluate")
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// The one every quantum textbook opens with, and the one the design's scene draws: an H and a
    /// CNOT put half the probability on |00> and half on |11>, and **none** on |01> or |10>. That
    /// last part is the whole content of entanglement — a simulator that got the marginals right but
    /// the correlation wrong would show 25% four times and look perfectly reasonable.
    #[test]
    fn a_bell_pair_is_half_00_and_half_11_and_nothing_else() {
        let d = dist(
            r#"
fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    H(a);
    CNOT(a, b);
    cbit r1 = measure(a);
    cbit r2 = measure(b);
    return 0;
}
"#,
        );
        assert_eq!(d.measured, vec![0, 1]);
        assert_eq!(d.probs.len(), 4);
        assert!(close(d.probs[0b00], 0.5), "{:?}", d.probs);
        assert!(close(d.probs[0b11], 0.5), "{:?}", d.probs);
        assert!(
            close(d.probs[0b01], 0.0) && close(d.probs[0b10], 0.0),
            "{:?}",
            d.probs
        );
        assert_eq!(d.label(0b00), "|00>");
        assert_eq!(d.label(0b11), "|11>");
    }

    /// X on a qubit prepared in |0> is a certainty, not a coin flip. Catches a transposed matrix,
    /// which a symmetric gate like H would not.
    #[test]
    fn x_flips_a_qubit_with_certainty() {
        let d = dist(
            r#"
fn main() -> int {
    qubit a = |0>;
    X(a);
    cbit r = measure(a);
    return 0;
}
"#,
        );
        assert_eq!(d.probs.len(), 2);
        assert!(close(d.probs[1], 1.0), "{:?}", d.probs);
    }

    /// ★ `qubit a = |1>;` prepares |1>, and the QASM backend emits an `x q[0];` to say so. An
    /// evaluator that always started from |0…0> would report this circuit as measuring 0 with
    /// certainty — the exact opposite of what the program does — and every "sums to 1" check would
    /// still pass, because an ignored preparation leaves a perfectly normalised wrong answer.
    #[test]
    fn a_qubit_prepared_in_one_starts_there() {
        let d = dist(
            r#"
fn main() -> int {
    qubit a = |1>;
    cbit r = measure(a);
    return 0;
}
"#,
        );
        assert!(
            close(d.probs[1], 1.0),
            "prepared |1> but measured {:?}",
            d.probs
        );
    }

    /// ...and it has to compose with the gates that follow. H on |1> is |->, which measures 50/50 —
    /// the same *marginal* as H on |0>, so this only differs from the bug once a second gate reads
    /// the phase. The Bell pair built from |1> is the cheapest circuit where it does: it lands on
    /// |01> and |10> rather than |00> and |11>.
    #[test]
    fn a_prepared_state_composes_with_the_gates_after_it() {
        let d = dist(
            r#"
fn main() -> int {
    qubit a = |0>;
    qubit b = |1>;
    H(a);
    CNOT(a, b);
    cbit r1 = measure(a);
    cbit r2 = measure(b);
    return 0;
}
"#,
        );
        assert!(close(d.probs[0b01], 0.5), "{:?}", d.probs);
        assert!(close(d.probs[0b10], 0.5), "{:?}", d.probs);
        assert!(
            close(d.probs[0b00], 0.0) && close(d.probs[0b11], 0.0),
            "{:?}",
            d.probs
        );
    }

    /// Probabilities are a distribution. If a gate is not unitary — a dropped normalisation, a sign
    /// on the wrong half of H — this is what notices, on every fixture at once.
    #[test]
    fn every_distribution_sums_to_one() {
        for src in [
            "fn main() -> int { qubit a = |0>; H(a); cbit r = measure(a); return 0; }",
            "fn main() -> int { qubit a = |0>; qubit b = |0>; H(a); CNOT(a, b); cbit r = measure(a); cbit s = measure(b); return 0; }",
            "fn main() -> int { qubit a = |1>; H(a); cbit r = measure(a); return 0; }",
        ] {
            let d = dist(src);
            let total: f64 = d.probs.iter().sum();
            assert!(close(total, 1.0), "{} sums to {}", src, total);
        }
    }

    /// A qubit that is never measured must not appear as a column in the outcome labels. Otherwise a
    /// 2-qubit circuit with one measurement shows four rows, two of which can never occur.
    #[test]
    fn only_measured_qubits_become_columns_of_the_outcome() {
        let d = dist(
            r#"
fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    H(a);
    CNOT(a, b);
    cbit r = measure(a);
    return 0;
}
"#,
        );
        assert_eq!(d.measured, vec![0]);
        assert_eq!(d.probs.len(), 2);
        assert!(
            close(d.probs[0], 0.5) && close(d.probs[1], 0.5),
            "{:?}",
            d.probs
        );
    }

    /// A gate that cannot be computed must be refused. Skipping it would print a confident
    /// distribution of a different circuit.
    #[test]
    fn a_gate_that_cannot_be_computed_is_refused() {
        let mut state = vec![C::ONE, C::ZERO];
        let err = apply(&mut state, &QirGate::U3(1.0, 0.0, 0.0), &[0]).unwrap_err();
        assert!(err.contains("u3"), "{}", err);
        assert_eq!(state, [C::ONE, C::ZERO]);
    }

    #[test]
    fn rotations_use_their_angle() {
        let d = dist(
            "fn main() -> int { qubit a = |0>; RX(PI / 3.0, a); cbit r = measure(a); return 0; }"
                .replace("PI", "3.141592653589793")
                .as_str(),
        );
        assert!(close(d.probs[1], 0.25), "{:?}", d.probs);

        // Exact amplitudes, including the phase, from the definition of each gate in OpenQASM 3.
        let (c, s) = (0.6f64, 0.8f64);
        let angle = 2.0 * s.atan2(c);
        for (gate, zero, one) in [
            (QirGate::RX(angle), (c, 0.0), (0.0, -s)),
            (QirGate::RY(angle), (c, 0.0), (s, 0.0)),
            (QirGate::RZ(angle), (c, -s), (0.0, 0.0)),
        ] {
            let mut state = vec![C::ONE, C::ZERO];
            apply(&mut state, &gate, &[0]).unwrap();
            for (got, (re, im)) in state.iter().zip([zero, one]) {
                assert!(
                    close(got.re, re) && close(got.im, im),
                    "{:?}: {:?}",
                    gate,
                    state
                );
            }
        }
        let mut state = vec![C::ZERO, C::ONE];
        apply(&mut state, &QirGate::RZ(angle), &[0]).unwrap();
        assert!(
            close(state[1].re, c) && close(state[1].im, s),
            "{:?}",
            state
        );
    }

    /// Labels read wire 0 first, left to right, so they line up with the circuit above them.
    #[test]
    fn labels_read_the_top_wire_first() {
        let d = Distribution {
            measured: vec![0, 1, 2],
            probs: vec![0.0; 8],
            branched: false,
        };
        assert_eq!(d.label(0b100), "|100>", "bit for wire 0 must be leftmost");
        assert_eq!(d.label(0b001), "|001>");
    }

    /// Ranking is what puts the two outcomes that matter at the top of a 16-row table. Ties keep
    /// their basis order, so a uniform distribution does not shuffle between frames.
    #[test]
    fn ranking_orders_by_probability_and_keeps_ties_stable() {
        let d = Distribution {
            measured: vec![0, 1],
            probs: vec![0.1, 0.4, 0.0, 0.4],
            branched: false,
        };
        assert_eq!(d.ranked(), vec![(1, 0.4), (3, 0.4), (0, 0.1), (2, 0.0)]);
    }

    // ---- Branches ----

    fn run(src: &str) -> Vec<Branch> {
        // Not optimized: `-O` removes gates on qubits that are never measured.
        let res = Compiler::compile_with_stats(src, false).expect("the fixture must compile");
        simulate(&res.ir).expect("the fixture must be simulated")
    }

    fn amp(re: f64, im: f64) -> Amplitude {
        Amplitude { re, im }
    }

    /// Each branch as `(its bits, first bit on the left; its probability)`.
    fn outcomes(branches: &[Branch]) -> Vec<(String, f64)> {
        branches
            .iter()
            .map(|b| (text(&b.bits), b.probability))
            .collect()
    }

    fn text(bits: &[bool]) -> String {
        bits.iter().map(|b| if *b { '1' } else { '0' }).collect()
    }

    fn assert_outcomes(branches: &[Branch], expected: &[(&str, f64)]) {
        let got = outcomes(branches);
        assert_eq!(got.len(), expected.len(), "{:?}", got);
        for ((bits, p), (expected_bits, expected_p)) in got.iter().zip(expected) {
            assert!(bits == expected_bits && close(*p, *expected_p), "{:?}", got);
        }
    }

    /// The sample as it is in the repository.
    fn teleport() -> String {
        include_str!("../../tests/teleport.qc").replace("\r\n", "\n")
    }

    /// Replace a part of a program that must be there exactly once.
    fn swap(src: &str, old: &str, new: &str) -> String {
        assert_eq!(src.matches(old).count(), 1, "{}", old);
        src.replace(old, new)
    }

    /// `teleport.qc` with another message, stopped before the received qubit is measured.
    fn teleport_state(prepare: &str) -> String {
        let src = swap(
            &teleport(),
            "qubit msg = |1>;",
            &format!("qubit msg = |0>; {}", prepare),
        );
        let end = src
            .find("    let result: cbit")
            .expect("the last measurement");
        format!("{}    return 0;\n}}\n", &src[..end])
    }

    /// Qubit 2 is `bob`. Bits 0 and 1 are `m1` and `m2`.
    const BOB: usize = 2;

    /// A message, and the state it must arrive in, worked out by hand.
    fn messages() -> Vec<(&'static str, [Amplitude; 2])> {
        let r = std::f64::consts::FRAC_1_SQRT_2;
        let (s, c) = 0.55f64.sin_cos();
        let (sp, cp) = 0.35f64.sin_cos();
        vec![
            ("", [amp(1.0, 0.0), amp(0.0, 0.0)]),
            ("X(msg);", [amp(0.0, 0.0), amp(1.0, 0.0)]),
            ("H(msg);", [amp(r, 0.0), amp(r, 0.0)]),
            ("H(msg); S(msg); Z(msg);", [amp(r, 0.0), amp(0.0, -r)]),
            (
                "RY(1.1, msg); RZ(0.7, msg);",
                [amp(c * cp, -c * sp), amp(s * cp, s * sp)],
            ),
        ]
    }

    #[test]
    fn teleport_has_four_equal_branches_and_always_receives_one() {
        let branches = run(&teleport());
        // m1, m2, result
        assert_outcomes(
            &branches,
            &[("001", 0.25), ("011", 0.25), ("101", 0.25), ("111", 0.25)],
        );
        // The same, added up over the branches.
        let p = probabilities(&branches, &[Wire::Bit(2)]).unwrap();
        assert!(close(p[0], 0.0) && close(p[1], 1.0), "{:?}", p);
    }

    #[test]
    fn teleport_delivers_every_state_in_all_four_branches() {
        for (prepare, expected) in messages() {
            let branches = run(&teleport_state(prepare));
            assert_outcomes(
                &branches,
                &[("00", 0.25), ("01", 0.25), ("10", 0.25), ("11", 0.25)],
            );
            for branch in &branches {
                let distance = branch.distance(&[BOB], &expected).unwrap();
                assert!(
                    distance < 1e-12,
                    "'{}' arrives wrong for {}: {}",
                    prepare,
                    text(&branch.bits),
                    distance
                );
            }
        }
    }

    /// A wrong correction must fail for exactly the results that lead to it.
    #[test]
    fn a_broken_teleport_fails_in_the_branches_with_the_bug() {
        let failing = |prepare: &str, old: &str, new: &str| -> Vec<String> {
            let (_, expected) = messages().into_iter().find(|m| m.0 == prepare).unwrap();
            let branches = run(&swap(&teleport_state(prepare), old, new));
            let result = check_every_branch(&branches, |b| {
                if b.is_state(&[BOB], &expected)? {
                    Ok(())
                } else {
                    Err("wrong state".to_string())
                }
            });
            let failed = result.err().unwrap_or_default();
            assert!(failed.iter().all(|f| close(f.probability, 0.25)));
            failed.iter().map(|f| text(&f.bits)).collect()
        };
        let any = "RY(1.1, msg); RZ(0.7, msg);";
        // Bits are m1, m2. X runs if m2 is 1, and Z runs if m1 is 1.
        assert!(failing(any, "X(bob);", "X(bob);").is_empty());
        assert_eq!(failing(any, "X(bob);", ""), ["01", "11"]);
        assert_eq!(failing(any, "Z(bob);", ""), ["10", "11"]);
        assert_eq!(failing(any, "Z(bob);", "S(bob);"), ["10", "11"]);
        assert_eq!(failing(any, "(m1 == 1)", "(m2 == 1)"), ["01", "10"]);
        assert_eq!(
            failing(any, "(m2 == 1)", "(m2 == 0)"),
            ["00", "01", "10", "11"]
        );
        // One input is not enough. Z only changes the global phase of |1>, the message in the
        // sample, so nothing goes wrong there without it.
        assert!(failing("X(msg);", "Z(bob);", "").is_empty());
        assert_eq!(failing("H(msg);", "Z(bob);", ""), ["10", "11"]);
    }

    #[test]
    fn a_measured_if_runs_the_right_side_in_each_branch() {
        let program = |body: &str| {
            format!(
                "fn main() -> int {{ qubit a = |0>; qubit b = |0>; qubit d = |0>; H(a); H(b); let r: cbit = measure(a); let s: cbit = measure(b); {} return 0; }}",
                body
            )
        };
        let flipped = |body: &str| -> Vec<bool> {
            run(&program(body))
                .iter()
                .map(|b| b.is_state(&[2], &[C::ZERO, C::ONE]).unwrap())
                .collect()
        };
        // Branches in the order r, s = 00, 01, 10, 11.
        assert_eq!(flipped("if (r == 1) { X(d); }"), [false, false, true, true]);
        assert_eq!(
            flipped("if (r == 0) { X(d); } else { Z(d); }"),
            [true, true, false, false]
        );
        assert_eq!(
            flipped("if (r == 1) { if (s == 0) { X(d); } } else { if (s == 1) { X(d); } }"),
            [false, true, true, false]
        );
        // A qubit that exists in one side only, and a measurement there.
        let branches = run(&program(
            "if (r == 1) { qubit e = |1>; H(e); CNOT(e, d); let t: cbit = measure(e); if (t == 1) { X(d); } }",
        ));
        assert_eq!(branches.len(), 6);
        assert!(branches
            .iter()
            .all(|b| b.is_state(&[2], &[C::ONE, C::ZERO]).unwrap()));
    }

    /// Exact states hold per branch and probabilities hold in total. Neither replaces the other.
    #[test]
    fn probabilities_add_up_over_branches() {
        let branches = run(
            "fn main() -> int { qubit a = |0>; qubit b = |0>; H(a); CNOT(a, b); let r: cbit = measure(a); return 0; }",
        );
        assert_outcomes(&branches, &[("0", 0.5), ("1", 0.5)]);
        for (branch, value) in branches.iter().zip([0, 1]) {
            let alone = std::slice::from_ref(branch);
            let p = probabilities(alone, &[Wire::Qubit(1)]).unwrap();
            assert!(close(p[value], 0.5) && close(p[1 - value], 0.0), "{:?}", p);
        }
        let p = probabilities(&branches, &[Wire::Bit(0), Wire::Qubit(1)]).unwrap();
        for (got, expected) in p.iter().zip([0.5, 0.0, 0.0, 0.5]) {
            assert!(close(*got, expected), "{:?}", p);
        }
        // `a` was measured, so only its bit can be read.
        let err = probabilities(&branches, &[Wire::Qubit(0)]).unwrap_err();
        assert!(err.contains("measured"), "{}", err);
        assert!(probabilities(&branches, &[Wire::Bit(1)]).is_err());
    }

    /// The first qubit is the leftmost digit, both in states and in probabilities.
    #[test]
    fn states_and_probabilities_use_the_same_order() {
        let branches = run(
            "fn main() -> int { qubit a = |0>; qubit b = |1>; qubit d = |0>; T(d); return 0; }",
        );
        let mut target = [C::ZERO; 4];
        target[0b01] = C::ONE;
        assert!(branches[0].is_state(&[0, 1], &target).unwrap());
        assert!(!branches[0].is_state(&[1, 0], &target).unwrap());
        let p = probabilities(&branches, &[Wire::Qubit(0), Wire::Qubit(1)]).unwrap();
        assert!(close(p[0b01], 1.0), "{:?}", p);
        let p = probabilities(&branches, &[Wire::Qubit(1), Wire::Qubit(2), Wire::Qubit(0)]);
        assert!(close(p.unwrap()[0b100], 1.0));
    }

    #[test]
    fn what_remains_is_in_order_and_has_length_one() {
        let branches = run(
            "fn main() -> int { qubit a = |1>; qubit b = |0>; qubit c = |1>; H(b);
             cbit m = measure(b); return 0; }",
        );
        assert_eq!(branches.len(), 2);
        for branch in &branches {
            let (qubits, state) = branch.remaining();
            assert_eq!(qubits, [0, 2]);
            assert!(close(state[0b11].norm_sqr(), 1.0), "{:?}", state);
        }
        let branch = run("fn main() -> int { qubit a = |1>; qubit b = |0>; return 0; }").remove(0);
        // `a` is the digit on the left.
        assert!(close(branch.remaining().1[0b10].norm_sqr(), 1.0));
    }

    #[test]
    fn comparing_states_ignores_the_global_phase_only() {
        let r = std::f64::consts::FRAC_1_SQRT_2;
        let plus = [amp(r, 0.0), amp(r, 0.0)];
        let minus = [amp(r, 0.0), amp(-r, 0.0)];
        let state = |gates: &str| {
            run(&format!(
                "fn main() -> int {{ qubit a = |0>; qubit b = |0>; {} return 0; }}",
                gates
            ))
            .remove(0)
        };
        assert!(state("H(a);").is_state(&[0], &plus).unwrap());
        // X Z X Z is -1.
        let flipped = state("H(a); Z(a); X(a); Z(a); X(a);");
        assert!(flipped.is_state(&[0], &plus).unwrap());
        // |+> and |-> give the same probabilities, but they are different states.
        assert!(!state("H(a); Z(a);").is_state(&[0], &plus).unwrap());
        assert!(state("H(a); Z(a);").is_state(&[0], &minus).unwrap());
        // A tiny error counts. In 1 minus the overlap it would be 2.5e-15.
        let nearly = state("H(a); RZ(0.0000001, a);");
        assert!(!nearly.is_state(&[0], &plus).unwrap());
        // A qubit that is entangled with another one has no state of its own.
        assert!(state("H(a); H(b);").is_state(&[0], &plus).unwrap());
        assert!(!state("H(a); CNOT(a, b);").is_state(&[0], &plus).unwrap());
        // Expected states must make sense.
        assert!(flipped.is_state(&[0], &[amp(1.0, 0.0); 2]).is_err());
        assert!(flipped.is_state(&[0, 1], &plus).is_err());
        assert!(flipped.is_state(&[7], &plus).is_err());
    }

    #[test]
    fn impossible_results_have_no_branch_but_unlikely_ones_do() {
        let measured = |gates: &str| {
            run(&format!(
                "fn main() -> int {{ qubit a = |0>; {} let r: cbit = measure(a); return 0; }}",
                gates
            ))
        };
        assert_outcomes(
            &measured("H(a); T(a); T(a); S(a); Z(a); H(a);"),
            &[("0", 1.0)],
        );
        assert_outcomes(&measured("RX(3.141592653589793, a);"), &[("1", 1.0)]);
        let unlikely = measured("RX(0.000001, a);");
        assert_eq!(unlikely.len(), 2);
        assert!((unlikely[1].probability / 2.5e-13 - 1.0).abs() < 1e-6);
    }

    /// Two results in the same bit: the first is overwritten, but it did happen.
    #[test]
    fn a_reused_bit_keeps_its_branches_apart() {
        let branches = run(
            "fn main() -> int { mut cbit c[1]; qubit d = |0>; for i in range(0, 2) { qubit a = |0>; H(a); if (i == 0) { CNOT(a, d); } c[0] = measure(a); } return 0; }",
        );
        assert_outcomes(
            &branches,
            &[("0", 0.25), ("0", 0.25), ("1", 0.25), ("1", 0.25)],
        );
        let p = probabilities(&branches, &[Wire::Bit(0), Wire::Qubit(0)]).unwrap();
        assert!(p.iter().all(|p| close(*p, 0.25)), "{:?}", p);
    }

    /// Without a measured `if`, collapsing at once and reading at the end must agree.
    #[test]
    fn branches_agree_with_measuring_at_the_end() {
        let mut seed = 20261225u64;
        let mut random = |below: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % below
        };
        let mut split = 0;
        for _ in 0..200 {
            let n = 2 + random(4);
            let mut src = format!(
                "fn main() -> int {{\n    qreg q[{}] = |{}>;\n",
                n,
                "0".repeat(n)
            );
            let mut live: Vec<usize> = (0..n).collect();
            for step in 0..30 {
                let a = live[random(live.len())];
                let b = live[random(live.len())];
                src += &match random(12) {
                    0..=2 => format!("    H(q[{}]);\n", a),
                    3 => format!("    T(q[{}]);\n", a),
                    4 => format!("    Y(q[{}]);\n", a),
                    5 => format!("    RX(0.{}, q[{}]);\n", 1 + random(9), a),
                    6 => format!("    RY(1.{}, q[{}]);\n", random(10), a),
                    7 => format!("    RZ(2.{}, q[{}]);\n", random(10), a),
                    8 if a != b => format!("    SWAP(q[{}], q[{}]);\n", a, b),
                    11 if live.len() > 1 && step > 5 => {
                        live.retain(|q| *q != a);
                        format!("    let r{}: cbit = measure(q[{}]);\n", a, a)
                    }
                    _ if a != b => format!("    CNOT(q[{}], q[{}]);\n", a, b),
                    _ => continue,
                };
            }
            src += "    return 0;\n}\n";
            let ir = Compiler::compile_with_stats(&src, false).expect(&src).ir;
            let flat = flatten(&ir).unwrap();
            let at_the_end = evaluate(&flat).unwrap();
            let wires: Vec<Wire> = at_the_end
                .measured
                .iter()
                .map(|wire| {
                    let bit = flat.steps.iter().find_map(|s| match s {
                        Step::Measure { qubit, cbit } if qubit == wire => Some(*cbit),
                        _ => None,
                    });
                    Wire::Bit(bit.unwrap())
                })
                .collect();
            let branches = simulate(&ir).unwrap();
            split += branches.len() - 1;
            let p = probabilities(&branches, &wires).unwrap();
            assert_eq!(p.len(), at_the_end.probs.len());
            for (a, b) in p.iter().zip(&at_the_end.probs) {
                assert!(close(*a, *b), "{}\n{:?}\n{:?}", src, p, at_the_end.probs);
            }
        }
        assert!(
            split > 200,
            "too few measurements with two results: {}",
            split
        );
    }

    /// Dropping measured qubits is what keeps many measurements affordable.
    #[test]
    fn only_qubits_in_use_count_towards_the_limit() {
        let loops = |times: usize, gates: &str| {
            let src = format!(
                "fn main() -> int {{\n    for i in range(0, {}) {{\n        qubit t = |1>;\n        {}\n        let r: cbit = measure(t);\n    }}\n    return 0;\n}}\n",
                times, gates
            );
            simulate(&Compiler::compile_with_stats(&src, false).unwrap().ir)
        };
        // 60 qubits, each measured with a certain result.
        let one = loops(60, "").unwrap();
        assert_outcomes(&one, &[(&"1".repeat(60), 1.0)]);
        assert_eq!(loops(8, "H(t);").unwrap().len(), 256);
        // The limit counts all branches together. 18 idle qubits leave room for two results, and
        // the error points at the declaration in the loop.
        let idle = |times: usize| {
            let src = format!(
                "fn main() -> int {{\n    qreg q[18] = |{}>;\n    for i in range(0, {}) {{\n        qubit t = |0>; H(t); let r: cbit = measure(t);\n    }}\n    return 0;\n}}\n",
                "0".repeat(18),
                times
            );
            simulate(&Compiler::compile_with_stats(&src, false).unwrap().ir)
        };
        assert_eq!(idle(2).unwrap().len(), 4);
        let err = idle(3).unwrap_err();
        assert_eq!(err.loc.map(|l| l.line), Some(4), "{}", err);
        assert!(err.message.contains("19 qubits in 4 branches"), "{}", err);
        assert!(err.too_large);
    }

    /// Gates cost time but no memory, so they have a limit of their own.
    #[test]
    fn a_long_circuit_is_refused_instead_of_taking_forever() {
        let src =
            "fn main() -> int { qreg q[3] = |000>; for i in range(0, 50) { X(q[0]); } return 0; }";
        let ir = Compiler::compile_with_stats(src, false).unwrap().ir;
        // 50 gates and the end of the program on 8 amplitudes, after creating the qubits.
        assert!(simulate_within(&ir, 1 + 2 + 4 + 51 * 8).is_ok());
        let err = simulate_within(&ir, 1 + 2 + 4 + 51 * 8 - 1).unwrap_err();
        assert!(err.too_large, "{}", err);
        assert!(err.message.contains("changes more than"), "{}", err);
        // Other errors are not about the size.
        assert!(!simulate(&QirModule::new("empty")).unwrap_err().too_large);
    }

    #[test]
    fn parts_keep_the_phase_and_the_probability() {
        let close = |parts: Vec<Vec<C>>, expected: &[&[C]]| {
            assert_eq!(parts.len(), expected.len(), "{:?}", parts);
            for (a, b) in parts
                .iter()
                .flatten()
                .zip(expected.iter().flat_map(|e| e.iter()))
            {
                assert!(a.add(b.scale(-1.0)).norm_sqr() < 1e-24, "{:?}", parts);
            }
        };
        // a is measured, b and c are entangled, and d is alone with a phase of -1.
        let branches = run(
            "fn main() -> int { qubit a = |0>; qubit b = |0>; qubit c = |0>; qubit d = |1>;
            H(a); H(b); CNOT(b, c); Z(d); let r: cbit = measure(a); return 0; }",
        );
        assert_eq!(branches.len(), 2);
        for branch in &branches {
            // Two states for b, one for each value of c.
            close(
                branch.parts(&[1]).unwrap(),
                &[&[amp(-0.5, 0.0), C::ZERO], &[C::ZERO, amp(-0.5, 0.0)]],
            );
            // Together b and c have one. The first qubit is the leftmost digit.
            let (o, z) = (amp(-0.5, 0.0), C::ZERO);
            close(branch.parts(&[1, 2]).unwrap(), &[&[o, z, z, o]]);
            close(
                branch.parts(&[3, 1, 2]).unwrap(),
                &[&[z, z, z, z, o, z, z, o]],
            );
            assert!(branch.parts(&[0]).unwrap_err().contains("measured"));
        }
        close(
            run("fn main() -> int { return 0; }")[0].parts(&[]).unwrap(),
            &[&[C::ONE]],
        );
    }

    #[test]
    fn unsupported_operations_are_errors_with_a_position() {
        let src = "fn main() -> int {\n    qubit a = |0>;\n    H(a);\n    return 0;\n}\n";
        let ir = Compiler::compile_with_stats(src, false).unwrap().ir;
        let with = |op: QirOp| {
            let mut ir = ir.clone();
            let func = &mut ir.functions[0];
            let block = func.blocks.get_mut(&func.entry_block).unwrap();
            let gate = |op: &QirOp| matches!(op, QirOp::ApplyGate { .. });
            let at = block.ops.iter().position(gate).unwrap();
            block.ops[at] = op;
            simulate(&ir).unwrap_err()
        };
        let qubit = crate::qir::QubitId(0);
        let gate = |gate: QirGate, q: usize| QirOp::ApplyGate {
            gate,
            args: vec![QirValue::Qubit(crate::qir::QubitId(q))],
            result: None,
        };
        for (op, expected) in [
            (QirOp::Reset { qubit }, "Reset"),
            (gate(QirGate::U3(1.0, 0.0, 0.0), 0), "u3"),
            (gate(QirGate::CNOT, 0), "takes 2"),
            (gate(QirGate::H, 5), "no state here"),
        ] {
            let err = with(op);
            assert!(err.message.contains(expected), "{}", err);
            let at = err.loc.map(|loc| (loc.line, loc.column));
            assert_eq!(at, Some((3, 5)), "{}", err);
        }
    }
}
