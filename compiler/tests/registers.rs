//! The registers of the output: their names, their order, and what never becomes a name.
mod common;
use common::{body, compile_opt, main_with, ok, registers};
use qclang_compiler::Compiler;
use std::collections::HashSet;

/// Only the registers for classical bits of a `main` that has qubits `a` to `d` and a register `q`.
fn bits(stmts: &str) -> Vec<String> {
    let start = "qubit a = |0>; qubit b = |0>; qubit d = |0>; qubit e = |0>; qreg q[4] = |0000>;";
    let mut found = registers(&ok(&main_with(&format!("{start} {stmts}"))));
    let qubits = found.iter().position(|r| r.starts_with("bit"));
    found.split_off(qubits.unwrap_or(found.len()))
}

/// The table of the design document. Unnamed bits come from a tuple here.
#[test]
fn every_declaration_gets_a_register_with_its_name() {
    let two = "let t: (cbit, cbit) = (measure(b), measure(d));";
    for (stmts, expected) in [
        ("cbit r = measure(a);", "bit[1] r"),
        ("mut cbit out[3];", "bit[3] out"),
        (
            &format!("cbit first = measure(a); {two} cbit last = measure(e);"),
            "bit[1] first; bit[2] c; bit[1] last",
        ),
        (
            &format!("{two} cbit c = measure(e);"),
            "bit[2] c_2; bit[1] c",
        ),
        (
            "if (measure(a) == 1) { X(b); } cbit r = measure(b); if (measure(d) == 1) { X(e); }",
            "bit[1] c; bit[1] r; bit[1] c_2",
        ),
        (
            "for i in range(0, 3) { cbit m = measure(q[i]); }",
            "bit[1] m; bit[1] m_2; bit[1] m_3",
        ),
        (
            "for i in range(0, 2) { cbit m = measure(q[i]); cbit n = measure(q[i + 2]); }",
            "bit[1] m; bit[1] n; bit[1] m_2; bit[1] n_2",
        ),
        (
            "for i in range(0, 2) { cbit m = measure(q[i]); } cbit m_2 = measure(a);",
            "bit[1] m; bit[1] m_3; bit[1] m_2",
        ),
        (
            "cbit m = measure(a); if (true) { cbit m = measure(b); }",
            "bit[1] m; bit[1] m_2",
        ),
        // One register for a loop, for those who want it.
        (
            "mut cbit m[3]; for i in range(0, 3) { m[i] = measure(q[i]); }",
            "bit[3] m",
        ),
        ("mut cbit one[1]; mut cbit r = 0;", "bit[1] one; bit[1] r"),
        ("cbit r = measure(a); cbit s = r;", "bit[1] r"),
    ] {
        assert_eq!(bits(stmts).join("; "), expected, "{stmts}");
    }
}

#[test]
fn qubits_come_first_and_keep_their_first_name() {
    let program = main_with(
        "qubit a = |0>; cbit r = measure(a); qreg data[2] = |01>; let b: qreg[2] = data;
         for i in range(0, 2) { qubit anc = |0>; CNOT(b[i], anc); } H(|0>);",
    );
    let qasm = ok(&program);
    assert_eq!(
        registers(&qasm).join("; "),
        "qubit[1] a; qubit[2] data; qubit[1] anc; qubit[1] anc_2; qubit[1] q; bit[1] r"
    );
    assert!(
        qasm.ends_with(
            "bit[1] r;

r[0] = measure a[0];
x data[1];
cx data[0], anc[0];
cx data[1], anc_2[0];
h q[0];
"
        ),
        "{qasm}"
    );
}

#[test]
fn functions_name_what_they_create() {
    let functions = "fn read(q: qubit) -> cbit { return measure(q); }
        fn read_m(q: qubit) -> cbit { cbit m = measure(q); return m; }
        fn both(a: qubit, b: qubit) -> (cbit, cbit) { return (measure(a), measure(b)); }
        fn fresh() -> qubit { return |1>; }
        fn helper(inner: qubit) -> qubit { qubit anc = |0>; CNOT(inner, anc); return inner; }
        fn again(mut r: cbit, q: qubit) -> cbit { r = measure(q); return r; }";
    for (stmts, expected) in [
        // A parameter creates nothing.
        (
            "qubit a = |0>; let b: qubit = helper(a); let c: qubit = helper(b);",
            "qubit[1] a; qubit[1] anc; qubit[1] anc_2",
        ),
        // Without a variable in the function, the first one of the caller counts.
        (
            "let a: qubit = fresh(); cbit r = read(a);",
            "qubit[1] a; bit[1] r",
        ),
        ("cbit r = read_m(|0>);", "qubit[1] q; bit[1] m"),
        // Inside a tuple there is none.
        (
            "let t: (cbit, cbit) = both(|0>, |1>); cbit r = read(fresh());",
            "qubit[3] q; bit[2] c; bit[1] r",
        ),
        // A variable that takes something out of a tuple creates nothing.
        (
            "let t: (qubit, qubit) = (|0>, |1>); let a: qubit = t.0; let u: (cbit, cbit) = both(a, |1>); cbit r = u.0;",
            "qubit[3] q; bit[2] c",
        ),
        // `out[i]` is the bit that the function measures into.
        (
            "qreg q[2] = |00>; mut cbit out[2]; for i in range(0, 2) { out[i] = read_m(q[i]); }",
            "qubit[2] q; bit[2] out",
        ),
        // The old result still has another name, so a new bit is needed.
        (
            "qubit a = |0>; qubit b = |0>; mut cbit r = measure(a); cbit old = r; r = measure(b);",
            "qubit[1] a; qubit[1] b; bit[1] r; bit[1] r_2",
        ),
        (
            "qubit a = |0>; qubit b = |0>; cbit old = measure(a); cbit new = again(old, b);",
            "qubit[1] a; qubit[1] b; bit[1] old; bit[1] r",
        ),
    ] {
        let qasm = ok(&format!("{functions}\n{}", main_with(stmts)));
        assert_eq!(registers(&qasm).join("; "), expected, "{stmts}");
    }
}

#[test]
fn reserved_names_get_a_number() {
    let gates =
        "x y z h s sdg t tdg sx p rx ry rz cx cy cz ch cp crx cry crz swap ccx cswap cu id \
                 u1 u2 u3 phase cphase gphase U CX";
    let words = "OPENQASM angle array barrier bit box case complex const creg ctrl def default \
                 delay duration durationof end extern gate im include input inv negctrl output pow \
                 reset stretch switch uint void pi tau euler";
    for name in gates.split_whitespace().chain(words.split_whitespace()) {
        let qasm = ok(&main_with(&format!("qubit {name} = |0>;")));
        assert_eq!(registers(&qasm), [format!("qubit[1] {name}_2")]);
        assert_eq!(
            bits(&format!("cbit {name} = measure(a);")),
            [format!("bit[1] {name}_2")]
        );
    }
    // Qiskit's samplers refuse them for bits only.
    for name in "items keys ndim self shape size values".split(' ') {
        let qasm = ok(&main_with(&format!("qubit {name} = |0>;")));
        assert_eq!(registers(&qasm), [format!("qubit[1] {name}")]);
        assert_eq!(
            bits(&format!("cbit {name} = measure(a);")),
            [format!("bit[1] {name}_2")]
        );
    }
}

#[test]
fn no_name_is_used_twice() {
    for (stmts, expected) in [
        // Qubits and bits share one list of names.
        (
            "qubit c = |0>; if (measure(|0>) == 1) { X(c); }",
            "qubit[1] c; qubit[1] q; bit[1] c_2",
        ),
        (
            "qubit q = |0>; H(|0>); qubit q_2 = |0>;",
            "qubit[1] q; qubit[1] q_3; qubit[1] q_2",
        ),
        (
            "qubit a = |0>; cbit size = measure(a); if (true) { qubit size = |0>; }",
            "qubit[1] a; qubit[1] size; bit[1] size_2",
        ),
        // Names from the program come before numbers, wherever they stand.
        (
            "qubit x = |0>; qubit x_2 = |0>; if (true) { qubit x_2 = |0>; qubit x_3 = |0>; }",
            "qubit[1] x_4; qubit[1] x_2; qubit[1] x_2_2; qubit[1] x_3",
        ),
        // Qiskit reads `A` as `esc_A`.
        (
            "qubit A = |0>; qubit esc_A = |0>;",
            "qubit[1] A; qubit[1] esc_A_2",
        ),
        // A classical variable is not in the output.
        ("let r: int = 1; if (true) { qubit r = |0>; }", "qubit[1] r"),
    ] {
        assert_eq!(
            registers(&ok(&main_with(stmts))).join("; "),
            expected,
            "{stmts}"
        );
    }
}

/// Random programs: every qubit and bit keeps the place in which it was created, no name appears
/// twice, and every name of the program is kept unless it is reserved.
#[test]
fn random_programs_keep_the_order_of_their_bits() {
    let mut state = 11u64;
    let mut below = |n: usize| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as usize % n
    };
    const NAMES: [&str; 12] = [
        "c", "c_2", "m", "m_2", "m_3", "q", "q_2", "x", "x_2", "size", "A", "out",
    ];
    let (mut unnamed, mut most) = (0, 0);
    for _ in 0..400 {
        let mut names = HashSet::new();
        let mut stmts = String::new();
        for _ in 0..1 + below(7) {
            let mut name = || {
                let name = NAMES[below(NAMES.len())];
                names.insert(name);
                name
            };
            // Every statement stands in a block, so that names can be used again.
            stmts += &match name() {
                n if n.len() == 3 => {
                    let m = name();
                    format!("{{ mut cbit {n}[2]; {n}[1] = measure(|1>); if ({n}[1] == 1) {{ qubit {m} = |1>; }} }}\n")
                }
                n if n.len() % 2 == 1 => {
                    let m = name();
                    let pair = if n == m { "" } else { "H(|0>);" };
                    format!("for i in range(0, 3) {{ cbit {n} = measure(|0>); {{ cbit {m} = measure(|1>); }} {pair} }}\n")
                }
                n => format!("{{ let t: (cbit, cbit) = (measure(|0>), measure(|1>)); qreg {n}[2] = |01>; H({n}); }} if (measure(|1>) == 1) {{ H(|0>); }}\n"),
            };
        }
        let program = main_with(&stmts);
        let result = Compiler::compile_with_stats(&program, false).unwrap();

        // The IR numbers qubits and bits in the order in which they are created.
        let number = |text: &str| format!("{}[{}]", &text[..1], &text[1..]);
        let ir = result.ir.to_text();
        let measured = ir
            .lines()
            .filter_map(|line| line.trim().split_once(" = measure "));
        let measured: Vec<_> = measured
            .map(|(c, q)| format!("{} = measure {};", number(c), number(q)))
            .collect();
        let instructions = body(&result.qasm);
        let found = instructions.iter().filter(|line| line.contains("measure"));
        assert!(found.eq(&measured), "{program}\n{}", result.qasm);

        let all = registers(&result.qasm);
        let of_kind = |kind| all.iter().filter(move |r| r.starts_with(kind)).count();
        assert!(all[..of_kind("qubit")]
            .iter()
            .all(|r| r.starts_with("qubit")));
        let called: Vec<&str> = all.iter().map(|r| r.rsplit(' ').next().unwrap()).collect();
        let different: HashSet<&str> = called.iter().copied().collect();
        assert_eq!(different.len(), called.len(), "{program}\n{}", result.qasm);
        for name in names {
            let kept = different.contains(name);
            assert!(
                kept || name == "x" || name == "size",
                "{name}\n{program}\n{}",
                result.qasm
            );
        }
        assert!(!different.contains("x"));
        unnamed += called.iter().filter(|name| name.starts_with("c_")).count();
        most = most.max(called.len());

        // The names do not depend on `-O`.
        assert_eq!(registers(&compile_opt(&program).unwrap()), all, "{program}");
    }
    assert!(unnamed > 100 && most > 20, "{unnamed} {most}");
}

/// The search for a free number goes on where the last one stopped. Otherwise this takes minutes.
#[test]
fn a_long_loop_gets_all_its_numbers() {
    let qasm = ok(&main_with(
        "for i in range(0, 20000) { cbit m = measure(|0>); }",
    ));
    let all = registers(&qasm);
    assert_eq!(all.len(), 20_001);
    assert_eq!(all.last().unwrap(), "bit[1] m_20000");
}
