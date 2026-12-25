//! A tiny, independent dense statevector simulator for OpenQASM 3 *text*.
//!
//! It deliberately does not reuse the compiler's IR or simulator, so tests
//! can check the emitted program itself. Supports the subset QCLang emits:
//! h x y z s sdg t tdg rx ry rz cx swap and `measure` (recorded, not applied).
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
    fn apply_1q(&mut self, t: usize, m: [[C; 2]; 2]) {
        let bit = 1 << t;
        for i in 0..self.state.len() {
            if i & bit == 0 {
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
        match name {
            "h" => self.apply_1q(q[0], [[h, h], [h, -h]]),
            "x" => self.apply_1q(q[0], [[z, o], [o, z]]),
            "y" => self.apply_1q(q[0], [[z, -i], [i, z]]),
            "z" => self.apply_1q(q[0], [[o, z], [z, -o]]),
            "s" => self.apply_1q(q[0], [[o, z], [z, i]]),
            "sdg" => self.apply_1q(q[0], [[o, z], [z, -i]]),
            "t" => self.apply_1q(q[0], [[o, z], [z, ph(PI / 4.0)]]),
            "tdg" => self.apply_1q(q[0], [[o, z], [z, ph(-PI / 4.0)]]),
            "rx" => {
                let t = angle.unwrap();
                let (c, s) = ((t / 2.0).cos(), (t / 2.0).sin());
                self.apply_1q(q[0], [[o * c, -i * s], [-i * s, o * c]])
            }
            "ry" => {
                let t = angle.unwrap();
                let (c, s) = ((t / 2.0).cos(), (t / 2.0).sin());
                self.apply_1q(q[0], [[o * c, -o * s], [o * s, o * c]])
            }
            "rz" => {
                let t = angle.unwrap();
                self.apply_1q(q[0], [[ph(-t / 2.0), z], [z, ph(t / 2.0)]])
            }
            "cx" => {
                let (cb, tb) = (1 << q[0], 1 << q[1]);
                for idx in 0..self.state.len() {
                    if idx & cb != 0 && idx & tb == 0 {
                        self.state.swap(idx, idx | tb);
                    }
                }
            }
            "swap" => {
                let (ab, bb) = (1 << q[0], 1 << q[1]);
                for idx in 0..self.state.len() {
                    if idx & ab != 0 && idx & bb == 0 {
                        self.state.swap(idx, idx ^ ab ^ bb);
                    }
                }
            }
            other => panic!("unsupported gate in test simulator: {}", other),
        }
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
