//! A tiny, independent dense statevector simulator for OpenQASM 3 *text*.
//!
//! It deliberately does not reuse the compiler's IR or simulator, so tests
//! can check the emitted program itself. Supports the subset QCLang emits:
//! h x y z s sdg t tdg sx p rx ry rz cx cy cz ch cp crx cry crz swap ccx cswap and `measure`
//! (recorded, not applied).
use num_complex::Complex;
use std::f64::consts::{FRAC_1_SQRT_2, PI};

pub type C = Complex<f64>;

pub struct Circuit {
    pub n: usize,
    pub state: Vec<C>,
    /// (qubit, cbit) pairs in program order.
    pub measures: Vec<(usize, usize)>,
}

fn index(arg: &str) -> usize {
    let open = arg.find('[').expect("indexed operand");
    let close = arg.find(']').expect("indexed operand");
    arg[open + 1..close].parse().expect("integer index")
}

/// Simulate a QASM program; measurements must come last (as QCLang emits them
/// when no gate follows a measurement).
pub fn run(qasm: &str) -> Circuit {
    let n = qasm
        .lines()
        .find_map(|l| {
            l.trim()
                .strip_prefix("qubit[")
                .map(|r| r.trim_end_matches("] q;").parse::<usize>().unwrap())
        })
        .unwrap_or(0);
    let mut c = Circuit {
        n,
        state: vec![C::new(0.0, 0.0); 1 << n],
        measures: Vec::new(),
    };
    c.state[0] = C::new(1.0, 0.0);

    for line in qasm.lines().map(str::trim) {
        if line.is_empty()
            || line.starts_with("//")
            || line.starts_with("OPENQASM")
            || line.starts_with("include")
            || line.starts_with("qubit[")
            || line.starts_with("bit[")
        {
            continue;
        }
        let line = line.trim_end_matches(';');
        if let Some((cb, q)) = line.split_once(" = measure ") {
            c.measures.push((index(q), index(cb)));
            continue;
        }
        let (head, args) = line.split_once(' ').unwrap();
        let qs: Vec<usize> = args.split(',').map(|a| index(a.trim())).collect();
        assert!(c.measures.is_empty(), "gate after measurement: {}", line);
        let (name, angle) = match head.split_once('(') {
            Some((n, a)) => (n, Some(a.trim_end_matches(')').parse::<f64>().unwrap())),
            None => (head, None),
        };
        c.apply(name, angle, &qs);
    }
    c
}

impl Circuit {
    /// Apply `m` to the last qubit where all others are 1.
    fn apply_matrix(&mut self, q: &[usize], m: [[C; 2]; 2]) {
        let (target, controls) = q.split_last().unwrap();
        let bit = 1 << target;
        for i in 0..self.state.len() {
            if i & bit == 0 && controls.iter().all(|c| i >> c & 1 == 1) {
                let (a, b) = (self.state[i], self.state[i | bit]);
                self.state[i] = m[0][0] * a + m[0][1] * b;
                self.state[i | bit] = m[1][0] * a + m[1][1] * b;
            }
        }
    }

    fn apply(&mut self, name: &str, angle: Option<f64>, q: &[usize]) {
        let o = C::new(1.0, 0.0);
        let z = C::new(0.0, 0.0);
        let i = C::new(0.0, 1.0);
        let h = C::new(FRAC_1_SQRT_2, 0.0);
        let ph = |t: f64| C::from_polar(1.0, t);
        // Every `c` in front of a name is one more control: `ccx` is `x` with two.
        let base = name.trim_start_matches('c');
        let controls = name.len() - base.len();
        let targets = if base == "swap" { 2 } else { 1 };
        assert_eq!(q.len(), controls + targets, "wrong operands for {}", name);
        let turn = || angle.unwrap_or_else(|| panic!("{} without an angle", name));
        let matrix = match base {
            "h" => [[h, h], [h, -h]],
            "x" => [[z, o], [o, z]],
            "y" => [[z, -i], [i, z]],
            "z" => [[o, z], [z, -o]],
            "s" => [[o, z], [z, i]],
            "sdg" => [[o, z], [z, -i]],
            "t" => [[o, z], [z, ph(PI / 4.0)]],
            "tdg" => [[o, z], [z, ph(-PI / 4.0)]],
            // The square root of x: the eigenvalues 1 and -1 become 1 and i.
            "sx" => [
                [(o + i) * 0.5, (o - i) * 0.5],
                [(o - i) * 0.5, (o + i) * 0.5],
            ],
            "p" => [[o, z], [z, ph(turn())]],
            "rx" => {
                let (c, s) = ((turn() / 2.0).cos(), (turn() / 2.0).sin());
                [[o * c, -i * s], [-i * s, o * c]]
            }
            "ry" => {
                let (c, s) = ((turn() / 2.0).cos(), (turn() / 2.0).sin());
                [[o * c, -o * s], [o * s, o * c]]
            }
            "rz" => [[ph(-turn() / 2.0), z], [z, ph(turn() / 2.0)]],
            "swap" => {
                // Three cx, each with the controls of the whole gate.
                let (rest, ab) = q.split_at(controls);
                for (from, to) in [(ab[0], ab[1]), (ab[1], ab[0]), (ab[0], ab[1])] {
                    let operands = [rest, &[from, to]].concat();
                    self.apply_matrix(&operands, [[z, o], [o, z]]);
                }
                return;
            }
            _ => panic!("unsupported gate in test simulator: {}", name),
        };
        self.apply_matrix(q, matrix);
    }

    /// Probability distribution over the measured qubits, keyed by the bit
    /// string read in measurement order.
    pub fn measured_distribution(&self) -> Vec<(String, f64)> {
        let mut dist: std::collections::BTreeMap<String, f64> = Default::default();
        for (idx, amp) in self.state.iter().enumerate() {
            let p = amp.norm_sqr();
            if p < 1e-12 {
                continue;
            }
            let key: String = self
                .measures
                .iter()
                .map(|(q, _)| if idx >> q & 1 == 1 { '1' } else { '0' })
                .collect();
            *dist.entry(key).or_insert(0.0) += p;
        }
        dist.into_iter().collect()
    }
}

/// Are two states equal (exactly, not just up to global phase)?
pub fn states_equal(a: &[C], b: &[C]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).norm() < 1e-9)
}

pub fn distributions_equal(a: &[(String, f64)], b: &[(String, f64)]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|((ka, pa), (kb, pb))| ka == kb && (pa - pb).abs() < 1e-9)
}
