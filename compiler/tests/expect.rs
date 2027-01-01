//! `given ... expect ...`: the syntax, and that a promise is kept exactly when it is true.
use qclang_compiler::promise::{PromiseCounts, PromiseStatus};
use qclang_compiler::{CompilationResult, Compiler};

const MAIN: &str = "\nfn main() -> int { return 0; }\n";

/// Compile functions that `main` never calls.
fn build(functions: &str) -> Result<CompilationResult, Vec<String>> {
    Compiler::compile_with_stats(&format!("{}{}", functions, MAIN), false)
}

#[track_caller]
fn kept(functions: &str) {
    match build(functions) {
        Ok(res) => {
            assert!(res.promises.kept > 0, "nothing was checked: {}", functions);
            assert_eq!(res.promises.unchecked, 0, "{}", functions);
            assert!(res.warnings.is_empty(), "{:?}", res.warnings);
        }
        Err(errors) => panic!("{}\n{}", functions, errors.join("\n")),
    }
}

/// The program must fail with one error that contains all `parts`.
#[track_caller]
fn fails(functions: &str, parts: &[&str]) {
    let errors = match build(functions) {
        Ok(res) => panic!("accepted ({:?}): {}", res.promises, functions),
        Err(errors) => errors,
    };
    assert_eq!(errors.len(), 1, "{}", errors.join("\n"));
    for part in parts {
        assert!(errors[0].contains(part), "no '{}' in:\n{}", part, errors[0]);
    }
}

/// A function on one qubit: `gate(&"given 0 expect |1>", "X(q);")`.
fn gate(promise: &str, body: &str) -> String {
    format!(
        "fn f(q: qubit) -> qubit {} {{ {} return q; }}",
        promise, body
    )
}

fn bell(promise: &str) -> String {
    format!(
        "fn bell(a: qubit, b: qubit) -> (qubit, qubit)\n    {}\n{{ H(a); CNOT(a, b); return (a, b); }}",
        promise
    )
}

const TELEPORT: &str = "fn teleport(msg: qubit) -> qubit
    given any expect same as input
{
    qubit alice = |0>;
    qubit bob = |0>;
    H(alice);
    CNOT(alice, bob);
    CNOT(msg, alice);
    H(msg);
    cbit m1 = measure(msg);
    cbit m2 = measure(alice);
    if (m2 == 1) { X(bob); }
    if (m1 == 1) { Z(bob); }
    return bob;
}";

#[track_caller]
fn swap(source: &str, old: &str, new: &str) -> String {
    assert_eq!(source.matches(old).count(), 1, "{}", old);
    source.replace(old, new)
}

// ------------------------------------------------------------------ percentages

#[test]
fn percentages() {
    kept(&bell("given 00 expect 00: 50%, 11: 50%"));
    kept(&bell("given |00> expect |00>: 50%, |11>: 50%"));
    kept(&bell("given 10 expect 11: 50%, 00: 50%, 01: 0%"));
    fails(
        &bell("given 01 expect 00: 50%, 11: 50%"),
        &[
            "Promise error at line 2:5: 'bell' does not do what it promises",
            "given:    01",
            "expected: 00: 50%, 11: 50%",
            "actual:   01: 50%, 10: 50%",
        ],
    );
}

#[test]
fn a_result_that_is_not_listed_must_not_occur() {
    fails(
        &gate("given 0 expect 0: 100%", "RX(0.001, q);"),
        &["expected: 0: 100%", "actual:   0: 99.99998%, 1: 0.00002%"],
    );
}

/// 99.96% rounds to 100.0%, but that does not excuse the other result.
#[test]
fn rounding_does_not_hide_a_result_that_is_not_listed() {
    fails(
        &gate("given 0 expect 0: 100.0%", "RX(0.04, q);"),
        &[
            "expected: 0: 100.0%",
            "actual:   0: 99.96001%, 1: 0.03999%",
            "Every result that can occur has to be listed",
        ],
    );
    kept(&gate("given 0 expect 0: 100.0%, 1: 0.0%", "RX(0.04, q);"));
}

#[test]
fn whole_percentages_are_exact_and_decimals_are_rounded() {
    // RY(1.9106...) gives 0 with probability 1/3.
    let third = |promise: &str| gate(promise, "RY(1.9106332362490186, q);");
    kept(&third("given 0 expect 0: 33.3%, 1: 66.7%"));
    kept(&third("given 0 expect 0: 33.3333%, 1: 66.6667%"));
    fails(
        &third("given 0 expect 0: 33%, 1: 67%"),
        &[
            "actual:   0: 33.3333%, 1: 66.6667%",
            "Whole percentages are exact",
        ],
    );
    fails(&third("given 0 expect 0: 33.4%, 1: 66.6%"), &["actual"]);
}

#[test]
fn percentages_count_over_all_measurement_results() {
    // Each branch has a certain result; only together they are 50/50.
    kept("fn coin() -> cbit expect 0: 50%, 1: 50% { qubit q = |0>; H(q); return measure(q); }");
    kept(
        "fn f() -> (cbit, cbit) expect 00: 50%, 11: 50% {
            qubit a = |0>; qubit b = |0>; H(a);
            cbit x = measure(a);
            if (x == 1) { X(b); }
            cbit y = measure(b);
            return (x, y);
        }",
    );
}

// ----------------------------------------------------------------- exact states

#[test]
fn exact_states() {
    kept(&bell("given 00 expect |00> + |11>"));
    kept(&bell("given 10 expect |00> - |11>"));
    kept(&bell("given 10 expect -|00> + |11>"));
    kept(&bell(
        "given 01 expect 0.7071|01> + 0.7071|10> given 11 expect 2|01> - 2 * |10>",
    ));
    kept(&gate("given 0 expect |0> + i|1>", "H(q); S(q);"));
    kept(&gate("given 0 expect |0> + 1i|1>", "H(q); S(q);"));
    kept(&gate("given 0 expect i|0> - |1>", "H(q); S(q);"));
    kept(&gate(
        "given 0 expect |0> + (0 - i)|1>",
        "H(q); Z(q); S(q);",
    ));
    fails(
        &bell("given 00 expect |00> - |11>"),
        &[
            "expected: |00> - |11>",
            "actual:   |00> + |11>",
            "not the phases between the terms",
        ],
    );
}

#[test]
fn decimals_of_a_state_may_be_rounded() {
    // cos(0.5) = 0.8776, sin(0.5) = 0.4794
    let turn = |promise: &str| gate(promise, "RY(1.0, q);");
    kept(&turn("given 0 expect 0.8776|0> + 0.4794|1>"));
    kept(&turn("given 0 expect 0.88|0> + 0.48|1>"));
    // More digits are a stricter promise.
    fails(
        &turn("given 0 expect 0.8786|0> + 0.4775|1>"),
        &["actual:   0.8776|0> + 0.4794|1>"],
    );
    fails(
        &turn("given 0 expect 0.8|0> + 0.6|1>"),
        &[
            "expected: 0.8|0> + 0.6|1>",
            "actual:   0.8776|0> + 0.4794|1>",
        ],
    );
    // T gives (1 + i)/sqrt(2).
    kept(&gate(
        "given 0 expect 0.7071|0> + (0.5 + 0.5i)|1>",
        "H(q); T(q);",
    ));
    // Whole numbers, and decimals whose squares add up to 1, are exact.
    let nearly = "RY(1.2870025, q);";
    fails(
        &gate("given 0 expect 4|0> + 3|1>", nearly),
        &[
            "expected: 0.8|0> + 0.6|1>",
            "actual:   0.7999999|0> + 0.6000001|1>",
        ],
    );
    fails(&gate("given 0 expect 0.8|0> + 0.6|1>", nearly), &["actual"]);
    kept(&gate(
        "given 0 expect 0.80|0> + 0.60|1>",
        "RY(1.2870022175866, q);",
    ));
}

/// The simulated state is (0.8776 - 0.4794i)(|0> + |1>)/sqrt(2). Its global phase is left out.
#[test]
fn the_actual_state_is_shown_without_its_global_phase() {
    for (promise, actual) in [
        ("given 0 expect |0> - |1>", "|0> + |1>\n"),
        ("given 0 expect i|0> - |1>", "i|0> + i|1>\n"),
        ("given 0 expect |1>", "|0> + |1>"),
    ] {
        let actual = format!("actual:   {}", actual);
        fails(&gate(promise, "RZ(1.0, q); H(q);"), &[&actual]);
    }
}

#[test]
fn a_state_must_come_out_for_every_measurement_result() {
    let one = swap(
        TELEPORT,
        "given any expect same as input",
        "given 1 expect |1>",
    );
    kept(&one);
    fails(
        &swap(&one, "X(bob);", ""),
        &[
            "given:    1",
            "expected: |1>",
            "actual:   |0>",
            "when:     the measurements give 01 or 11 (50% of the time)",
        ],
    );
}

#[test]
fn an_entangled_qubit_has_no_state_of_its_own() {
    fails(
        "fn f(a: qubit, b: qubit) -> qubit given 00 expect |0> + |1> { H(a); CNOT(a, b); return a; }",
        &[
            "actual:   |0> (50%) or |1> (50%)",
            "end in a random mix",
        ],
    );
    fails(
        "fn f(a: qubit) -> qubit given 0 expect same as g { H(a); return a; }
         fn g(a: qubit) -> qubit { qubit b = |0>; H(a); CNOT(a, b); return a; }",
        &[
            "expected: |0> (50%) or |1> (50%)",
            "actual:   |0> + |1>",
            "random mix of states was expected",
        ],
    );
}

// ------------------------------------------------------------------ same as

#[test]
fn same_as_another_function() {
    let z = "fn flip(q: qubit) -> qubit { Z(q); return q; }";
    kept(&(gate("expect same as flip", "H(q); X(q); H(q);") + z));
    kept(&(gate("given any expect same as flip", "S(q); S(q);") + z));
    kept(&(gate("given 0 expect same as flip", "") + z));
    fails(
        &(gate("expect same as flip", "S(q);") + z),
        &[
            "given:    |0> + |1>",
            "expected: |0> - |1>",
            "actual:   |0> + i|1>",
        ],
    );
    fails(
        &(gate("expect same as flip", "X(q);") + z),
        &["given:    0", "expected: |0>", "actual:   |1>"],
    );
}

#[test]
fn same_as_finds_one_wrong_input_out_of_many() {
    let compare = |body: &str| {
        format!(
            "fn f(r: qreg[4]) -> qreg[4] expect same as g {{ {} return r; }}
             fn g(r: qreg[4]) -> qreg[4] {{ return r; }}",
            body
        )
    };
    // A phase that only |1101> gets, up to the global phase: 8 qubits in the check.
    kept(&compare("CNOT(r[0], r[1]); CNOT(r[0], r[1]);"));
    fails(
        &compare("CNOT(r[2], r[3]);"),
        &["given:    0010", "expected: |0010>", "actual:   |0011>"],
    );
    fails(
        &compare("Z(r[3]);"),
        &["given:    |0000> + |0001>", "actual:   |0000> - |0001>"],
    );
}

#[test]
fn same_as_works_on_registers_structs_and_values() {
    kept(
        "struct Pair { left: qubit, n: int, right: qubit };
         fn f(p: qreg[2], angle: float) -> Pair given any, angle = 1 / 2.0 expect same as g {
             RX(angle, p[0]); return Pair { right: p[1], n: 3, left: p[0] };
         }
         fn g(a: qubit, b: qubit, t: float) -> Pair {
             RX(t / 2, a); RX(t / 2, a); return Pair { left: a, n: 3, right: b };
         }",
    );
    fails(
        "fn f(q: qubit) -> (qubit, int) expect same as g { return (q, 1); }
         fn g(q: qubit) -> (qubit, int) { return (q, 2); }",
        &["expected: 2 as the returned value", "actual:   1"],
    );
}

// ---------------------------------------------------------------- given any

#[test]
fn given_any_covers_teleportation_in_one_check() {
    kept(TELEPORT);
    fails(
        &swap(TELEPORT, "Z(bob);", ""),
        &[
            "Promise error at line 2:5: 'teleport'",
            "given:    |0> + |1>",
            "expected: |0> + |1>",
            "actual:   |0> + |1> (50%) or |0> - |1> (50%)",
            "missing correction after a measurement",
        ],
    );
    fails(
        &swap(TELEPORT, "X(bob);", ""),
        &["given:    0", "actual:   |0> (50%) or |1> (50%)"],
    );
    for (old, new) in [
        ("H(alice);", ""),
        ("CNOT(alice, bob);", ""),
        ("CNOT(msg, alice);", "CNOT(alice, msg);"),
        ("H(msg);", ""),
        ("m2 == 1", "m1 == 1 | m2 == 1"),
        ("m1 == 1", "m1 == 0"),
        ("X(bob);", "Y(bob);"),
        ("Z(bob);", "S(bob);"),
    ] {
        let broken = swap(TELEPORT, old, new);
        assert!(build(&broken).is_err(), "{} -> {}", old, new);
    }
}

/// A single basis state is not enough: a missing `Z` is invisible for `|0>` and `|1>`.
#[test]
fn given_any_sees_what_basis_states_do_not() {
    let wrong = swap(TELEPORT, "Z(bob);", "");
    for promise in ["given 0 expect |0>", "given 1 expect |1>"] {
        kept(&swap(&wrong, "given any expect same as input", promise));
    }
    assert!(build(&wrong).is_err());
}

#[test]
fn given_any_with_a_fixed_result() {
    kept("fn fresh(q: qubit) -> qubit given any expect |0> { qubit z = |0>; return z; }");
    kept(
        "fn reset(q: qubit) -> qubit given any expect |0> {
            qubit z = |0>; CNOT(q, z); cbit c = measure(z); if (c == 1) { X(q); } return q;
        }",
    );
    fails(
        &gate("given any expect |0>", "H(q);"),
        &["given:    0", "expected: |0>", "actual:   |0> + |1>"],
    );
    fails(
        &gate("given any expect |0>", ""),
        &["given:    1", "expected: |0>", "actual:   |1>"],
    );
}

#[test]
fn classical_bits_are_inputs_and_outputs_too() {
    let f = |promise: &str, gate: &str| {
        format!(
            "fn f(c: cbit, q: qubit) -> (qubit, cbit) {} {{ if (c == 1) {{ {} }} return (q, c); }}
             fn g(c: cbit, q: qubit) -> (qubit, cbit) {{ if (c == 1) {{ Z(q); }} return (q, c); }}",
            promise, gate
        )
    };
    kept(&f(
        "given 10 expect 11: 100% given 01 expect 10: 100%",
        "X(q);",
    ));
    kept(&f("expect same as g", "Z(q);"));
    kept(&f("given 01 expect same as g", "X(q);"));
    fails(
        &f("expect same as g", "S(q);"),
        &[
            "given:    |0> + |1> with bit 1",
            "expected: |0> - |1> with bit 1",
            "actual:   |0> + i|1> with bit 1",
        ],
    );
    fails(
        &f("expect same as g", "X(q);"),
        &[
            "given:    10",
            "expected: |0> with bit 1",
            "actual:   |1> with bit 1",
        ],
    );
    kept("fn keep(c: cbit) -> cbit given any expect same as input { return c; }");
    fails(
        "fn flip(c: cbit) -> cbit given any expect same as input { return 0; }",
        &["given:    1", "expected: 1: 100%", "actual:   0: 100%"],
    );
}

#[test]
fn a_bit_parameter_can_be_overwritten() {
    kept(
        "fn f(mut c: cbit, q: qubit) -> cbit expect same as g { c = measure(q); return c; }
         fn g(c: cbit, q: qubit) -> cbit { return measure(q); }",
    );
}

/// Results of calls are stored in existing bits, which changes the numbers of later bits.
#[test]
fn returned_bits_are_found_after_renumbering() {
    let f = |result: &str| {
        format!(
            "fn read(q: qubit) -> cbit {{ return measure(q); }}
             fn f(a: qubit, b: qubit, c: qubit) -> (cbit, cbit, cbit) given 001 expect {}: 100% {{
                 mut cbit r[2]; r[0] = read(a); r[1] = read(b);
                 cbit last = measure(c);
                 return (last, r[0], r[1]);
             }}",
            result
        )
    };
    kept(&f("100"));
    fails(&f("001"), &["actual:   100: 100%"]);
}

/// Measuring along Y, with the results swapped in one of the functions. The basis states and
/// `|0> + |1>` give 50/50 in both.
#[test]
fn a_difference_that_only_a_complex_input_shows() {
    fails(
        "fn f(q: qubit) -> cbit expect same as g { S(q); H(q); return measure(q); }
         fn g(q: qubit) -> cbit { Z(q); S(q); H(q); return measure(q); }",
        &[
            "given:    |0> + i|1>",
            "expected: 0: 100%",
            "actual:   1: 100%",
        ],
    );
}

// ------------------------------------------------------------------ exact phase

#[test]
fn the_global_phase_only_matters_for_exactly() {
    kept(&gate(
        "given 1 expect |1> given 1 expect exactly -|1>",
        "Z(q);",
    ));
    fails(
        &gate("given 1 expect exactly |1>", "Z(q);"),
        &["expected: |1>", "actual:   -|1>", "Only the global phase"],
    );
    let z = "fn flip(q: qubit) -> qubit { Z(q); return q; }";
    let turn = "RZ(3.141592653589793, q);";
    kept(&(gate("expect same as flip", turn) + z));
    fails(
        &(gate("expect exactly same as flip", turn) + z),
        &[
            "given:    0",
            "expected: |0>",
            "actual:   -i|0>",
            "Only the global phase is different",
        ],
    );
    kept(&(gate("expect exactly same as flip", "S(q); S(q);") + z));
    kept(&gate(
        "given any expect exactly same as input",
        "Y(q); Y(q);",
    ));
    fails(
        &gate(
            "given any expect exactly same as input",
            "X(q); Z(q); X(q); Z(q);",
        ),
        &["given:    0", "expected: |0>", "actual:   -|0>"],
    );
}

/// Regression: the hint said to leave out `exactly`. In this Toffoli, `RX(pi/2)` stands in for the
/// square root of `X`, so |011> and |111> get an extra `-i` and the other inputs do not. Without
/// `exactly`, the promises hold and hide the mistake.
#[test]
fn the_hint_for_a_wrong_global_phase_does_not_hide_the_mistake() {
    let toffoli = |promise: &str| {
        format!(
            "fn crx(angle: float, q: qreg[3], c: int, t: int) -> qreg[3] {{
                H(q[t]); RZ(angle / 2.0, q[t]); CNOT(q[c], q[t]);
                RZ(-angle / 2.0, q[t]); CNOT(q[c], q[t]); H(q[t]);
                return q;
            }}
            fn toffoli(q: qreg[3]) -> qreg[3] {} {{
                let a: qreg[3] = crx(1.5707963267948966, q, 1, 0);
                CNOT(a[2], a[1]);
                let b: qreg[3] = crx(-1.5707963267948966, a, 1, 0);
                CNOT(b[2], b[1]);
                return crx(1.5707963267948966, b, 2, 0);
            }}",
            promise
        )
    };
    kept(&toffoli("given 011 expect |111> given 110 expect |110>"));
    kept(&toffoli("given 110 expect exactly |110>"));

    let errors = build(&toffoli("given 011 expect exactly |111>")).unwrap_err();
    assert_eq!(errors.len(), 1, "{}", errors.join("\n"));
    for part in [
        "actual:   -i|111>",
        "Only the global phase is different",
        "inside a controlled gate",
        "other inputs",
    ] {
        assert!(errors[0].contains(part), "no '{}' in:\n{}", part, errors[0]);
    }
    let text = errors[0].to_lowercase();
    assert!(!text.contains("leave out"), "{}", errors[0]);
}

#[test]
fn exactly_needs_a_function_that_fits_into_a_controlled_gate() {
    let helper = |undo: &str| {
        format!(
            "fn f(q: qubit) -> qubit given any expect exactly same as input {{
                qubit h = |1>; CNOT(q, h); {} return q;
            }}",
            undo
        )
    };
    kept(&helper("CNOT(q, h);"));
    fails(&helper(""), &["does not bring its helper qubits back"]);
    fails(
        &swap(TELEPORT, "expect same", "expect exactly same"),
        &["'teleport' measures a qubit"],
    );
    fails(
        "fn f(a: qubit, b: qubit) -> qubit given 00 expect exactly |0> { return a; }",
        &["does not return all qubits that it takes"],
    );
    fails(
        "fn f(q: qubit) -> cbit given 0 expect exactly 0: 100% { return measure(q); }",
        &["return only qubits", "Leave out `exactly`"],
    );
    fails(
        &gate("given 0 expect exactly 0: 100%", ""),
        &["percentages do not depend on the phase"],
    );
    fails(&gate("given any expect exactly |0>", ""), &["every input"]);
}

// ------------------------------------------------------------------- too large

/// A function on 20 qubits that flips those with a 1.
fn flip(bits: &str, promise: &str) -> String {
    let ones = bits.bytes().enumerate().filter(|(_, bit)| *bit == b'1');
    let gates: String = ones.map(|(i, _)| format!("X(q[{i}]); ")).collect();
    format!("fn f(inout q: qreg[20]) {promise} {{ {gates}}}")
}

/// 20 digits that start with 1 are too long for an integer.
#[test]
fn twenty_qubits_need_no_ket() {
    let zeros = "0".repeat(20);
    for bits in ["10000000000000000000", "11111111111111111111"] {
        for (given, expect) in [(zeros.as_str(), bits), (bits, zeros.as_str())] {
            kept(&flip(bits, &format!("given {given} expect {expect}: 100%")));
            kept(&flip(bits, &format!("given |{given}> expect |{expect}>")));
        }
        // A promise that is broken has the same error in both forms.
        let broken = |promise: String| build(&flip(&zeros, &promise)).unwrap_err();
        let errors = broken(format!("given {bits} expect {bits}: 50%, {zeros}: 50%"));
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains(bits), "{}", errors[0]);
        let kets = broken(format!(
            "given |{bits}> expect |{bits}>: 50%, |{zeros}>: 50%"
        ));
        assert_eq!(errors, kets);
    }
}

/// The digits of qubits can be that long, but a number cannot.
#[test]
fn long_digits_are_no_numbers() {
    let ones = "1".repeat(20);
    let long = format!("integer literal '{ones}' is out of range for a 64-bit integer");
    for promise in [
        format!("given 0 expect 1: {ones}%"),
        format!("given 0 expect {ones}|1>"),
        format!("given 0 expect |1> + {ones}|0>"),
        format!("given 0 expect ({ones} + i)|1>"),
    ] {
        fails(&gate(&promise, "X(q);"), &[&long]);
    }
    for body in [
        format!("int a = {ones};"),
        format!("int a = 1 + {ones} * 2;"),
        format!("qreg r[{ones}] = |0>;"),
        format!("for i in range(0, {ones}) {{ }}"),
    ] {
        fails(&gate("", &body), &[&long]);
    }
    // After any wrong size of a parameter, there is a second error about the `]`.
    let size = build(&format!("fn g(a: qreg[{ones}]) {{ }}")).unwrap_err();
    assert!(size[0].contains(&long), "{}", size.join("\n"));

    let twos = "2".repeat(20);
    let promise = format!("given 0 expect {twos}: 100%");
    fails(&gate(&promise, "X(q);"), &[&twos, "is out of range"]);
    let message = format!("Expected ':' and a percentage after '{ones}'");
    let promise = format!("given 0 expect {ones}");
    fails(&gate(&promise, "X(q);"), &[&message]);
}

/// Too many digits are the same mistake with and without a ket.
#[test]
fn more_digits_than_qubits() {
    let ones = "1".repeat(21);
    for digits in [ones.clone(), format!("|{ones}>")] {
        fails(
            &flip("", &format!("given {digits} expect same as input")),
            &["The input has 21 digits, but 'f' takes 20 qubits"],
        );
        let promise = format!("given {} expect {digits}: 100%", "0".repeat(20));
        let message = format!("'{ones}' has 21 digits, but the result of 'f' has 20 qubits");
        fails(&flip("", &promise), &[&message]);
    }
}

/// The user must hear about it, and must not be told that the promise was kept.
#[track_caller]
fn unchecked(functions: &str, reason: &str) {
    let res = build(functions).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let expected = PromiseCounts {
        kept: 0,
        unchecked: 1,
    };
    assert_eq!(res.promises, expected);
    assert_eq!(res.warnings.len(), 1);
    let warning = res.warnings[0].to_string();
    for part in ["the promise of 'f' was not checked: ", reason] {
        assert!(warning.contains(part), "{}", warning);
    }
}

#[test]
fn a_promise_that_is_too_large_is_reported() {
    let f = |size: usize, promise: &str| {
        format!(
            "fn f(r: qreg[{0}]) -> qreg[{0}] {1} {{ return r; }}",
            size, promise
        )
    };
    // Every input at once takes a second qubit for each input.
    kept(&f(10, "given any expect same as input"));
    unchecked(
        &f(11, "given any expect same as input"),
        "a single input such as `given 00000000000` may still fit",
    );
    kept(&f(11, "given 00000000001 expect 00000000001: 100%"));
    let zeros = "0".repeat(21);
    let ones = "1".repeat(21);
    for result in [
        format!("{}: 100%", zeros),
        format!("|{}>", zeros),
        format!("{}: 100%", ones),
        format!("|{}>", ones),
    ] {
        unchecked(
            &f(21, &format!("given {} expect {}", zeros, result)),
            "too large to simulate exactly",
        );
    }
}

#[test]
fn a_result_that_cannot_be_followed_is_reported() {
    unchecked(
        "fn f(q: qubit) -> cbit given 0 expect 0: 100% {
            cbit c = measure(q); if (c == 1) { return 0; } else { return 1; }
        }",
        "which classical bit the function returns depends on a measurement",
    );
    unchecked(
        "fn f(q: qubit) -> (cbit, bool) expect same as g { cbit c = measure(q); return (c, c == 1); }
         fn g(q: qubit) -> (cbit, bool) { cbit c = measure(q); return (c, c == 0); }",
        "also returns a number or bool that depends on a measurement",
    );
}

// ------------------------------------------------------------------- the build

#[test]
fn promises_are_checked_before_the_optimizer_and_for_functions_that_are_never_called() {
    // -O removes gates on qubits that are not measured in `main`.
    let program = |body: &str| {
        format!(
            "{} fn main() -> int {{ qubit a = |0>; let b: qubit = f(a); return 0; }}",
            gate("given 0 expect |0> + |1>", body)
        )
    };
    for optimize in [false, true] {
        let good = Compiler::compile_with_stats(&program("H(q);"), optimize).unwrap();
        assert_eq!(good.promises.kept, 1);
        assert!(Compiler::compile_with_stats(&program("X(q);"), optimize).is_err());
    }
}

#[test]
fn promises_do_not_change_the_output() {
    let program = |promise: &str| {
        format!(
            "{} fn main() -> int {{ qubit a = |0>; let b: qubit = f(a); cbit c = measure(b); return 0; }}",
            gate(promise, "H(q);")
        )
    };
    let with = Compiler::compile(&program("given 0 expect 0: 50%, 1: 50%")).unwrap();
    assert_eq!(with, Compiler::compile(&program("")).unwrap());
}

#[test]
fn every_broken_promise_is_reported() {
    let errors = build(
        "fn f(q: qubit) -> qubit given 0 expect |1> given 1 expect |1> given 1 expect |0> { return q; }",
    )
    .unwrap_err();
    assert_eq!(errors.len(), 2, "{:?}", errors);
}

#[test]
fn a_function_that_does_not_compile_is_an_error() {
    fails(
        "fn f(q: qubit) -> qubit given 0 expect |0> {
            cbit c = measure(q); let r: qubit = |0>;
            for i in range(0, 3) { if (c == 1 & i == 1) { X(r); } }
            while (c == 1) { X(r); }
            return r;
        }",
        &["while checking the promise of 'f' at line 1:25"],
    );
}

// ---------------------------------------------------------------------- syntax

#[test]
fn a_function_without_a_return_type_returns_nothing() {
    // The result is what the function leaves in its parameters.
    kept(
        "fn bell(a: qubit, b: qubit)
            given 00 expect 00: 50%, 11: 50%
            given 00 expect |00> + |11>
        { H(a); CNOT(a, b); }",
    );
    fails(
        "fn f(q: qubit) given 0 expect 0: 100% { cbit c = measure(q); }",
        &["'f' measures 'q' and does not return the result", "-> cbit"],
    );
}

#[test]
fn the_words_of_a_promise_are_still_ordinary_names() {
    let source = "fn same(given: int, expect: int) -> int { return given + expect; }
        fn any(as: qubit) -> qubit given 0 expect exactly |0> { let exactly: int = same(1, 2); return as; }
        fn main() -> int { let input: int = same(3, 4); qubit i = |0>; H(i); return input; }";
    let res = Compiler::compile_with_stats(source, false).unwrap();
    assert_eq!(res.promises.kept, 1);
}

#[test]
fn promises_that_make_no_sense_are_errors_with_a_hint() {
    for (promise, message, hint) in [
        (
            "given 0 expect 00: 100%",
            "The input has 1 digit, but 'bell' takes 2 qubits",
            "`given 00`",
        ),
        (
            "given 00 expect 0: 100%",
            "'0' has 1 digit, but the result of 'bell' has 2 qubits",
            "one digit",
        ),
        (
            "given 00 expect 00: 50%",
            "The percentages add up to 50%, not 100%",
            "List every result",
        ),
        (
            "given 00 expect 00: 50%, 11: 50.1%",
            "add up to 100.1%",
            "List every result",
        ),
        (
            "given 00 expect 00: 50%, 00: 50%",
            "'00' is listed twice",
            "once",
        ),
        (
            "given 00 expect 00: 50, 11: 50",
            "Expected '%' after the number, found ','",
            "`50%`",
        ),
        (
            "given 00 expect 11",
            "Expected ':' and a percentage after '11'",
            "`11: 100%`",
        ),
        (
            "given 02 expect 00: 100%",
            "'02' has digits other than 0 and 1",
            "0 or 1",
        ),
        (
            "given 00 expect |00> + |00>",
            "'00' is listed twice",
            "once",
        ),
        ("given 00 expect |0> + |11>", "'0' has 1 digit", "one digit"),
        (
            "given 00 expect 0|00>",
            "All amplitudes of the state are 0",
            "|00> + |11>",
        ),
        (
            "given 00 expect 0.5|00> + 0.5|11>",
            "add up to 0.5, not 1",
            "square root",
        ),
        (
            "given 00 expect |00> +",
            "Expected an amplitude or a basis state",
            "Example",
        ),
        (
            "given 00 expect",
            "Expected a result after `expect`",
            "percentages",
        ),
        ("given 00", "Expected `expect` after the input", "Example"),
        (
            "given expect 00: 100%",
            "Expected an input after `given`",
            "`given any`",
        ),
        (
            "expect 00: 50%, 11: 50%",
            "does not say which input",
            "`given 00 expect ...`",
        ),
        (
            "given any expect 00: 50%, 11: 50%",
            "depend on the input",
            "same as",
        ),
        (
            "expect same as nothing",
            "There is no function 'nothing'",
            "same as input",
        ),
        (
            "expect same as bell",
            "cannot be compared with 'bell'",
            "another function",
        ),
        (
            "expect same as main",
            "cannot be compared with 'main'",
            "another function",
        ),
        (
            "expect same input",
            "Expected `as` after `same`",
            "same as input",
        ),
        (
            "given 00, a = 1 expect 00: 100%",
            "'a' is not a number, bool or string",
            "one digit",
        ),
        (
            "given 00, x = 1 expect 00: 50%, 11: 50%",
            "'bell' has no parameter 'x'",
            "one digit",
        ),
    ] {
        fails(&bell(promise), &[message, "hint: ", hint, " at line "]);
    }
}

#[test]
fn values_of_classical_parameters_are_checked() {
    let f = |promise: &str| {
        format!(
            "fn f(q: qubit, angle: float, n: int) -> qubit {} {{ RX(angle * n, q); return q; }}",
            promise
        )
    };
    let half = "expect 0: 50%, 1: 50%";
    kept(&f(&format!(
        "given 0, angle = 3.141592653589793 / 4, n = 2 {}",
        half
    )));
    kept(&f(&format!(
        "given 0, n = 1, angle = -(1.5707963267948966) {}",
        half
    )));
    kept(&f("given 0, n = 1, angle = 0 expect |0>"));
    fails(
        &f("given any, angle = 0.5, n = 0 expect |0>"),
        &["given:    1, angle = 0.5, n = 0", "actual:   |1>"],
    );
    for (promise, message) in [
        ("given 0, n = 1", "does not say which value 'angle' has"),
        ("given 0, angle = 1, n = 1.5", "expected int, found float"),
        ("given 0, angle = 1, n = 1, n = 2", "'n' is given twice"),
        ("given 0, angle = 1, n = g(1)", "not a plain number"),
        ("given 0, angle = 1, n = 1 / 0", "Division by zero"),
        ("given 0, angle", "Expected '=' and a value after 'angle'"),
    ] {
        fails(&f(&format!("{} {}", promise, half)), &[message]);
    }
}

#[test]
fn some_functions_cannot_have_a_promise() {
    let errors = Compiler::compile("fn main() -> int expect 0: 100% { return 0; }").unwrap_err();
    assert!(
        errors[0].contains("`main` cannot have a promise"),
        "{:?}",
        errors
    );
    for (functions, message) in [
        ("fn f(n: int) -> int given n = 1 expect 0: 100% { return n; }", "no qubits or bits as a result"),
        ("fn f() -> qubit given 0 expect |0> { qubit q = |0>; return q; }", "takes no qubits or bits"),
        ("fn f(p: (qubit, int)) -> qubit given 0 expect |0> { return p.0; }", "holds more than qubits and bits"),
        ("fn f(q: qubit) -> cbit given 0 expect |0> { return measure(q); }", "returns measurement results"),
        ("fn f(q: qubit) -> cbit given any expect same as input { return measure(q); }", "takes 1 qubit but results in 1 bit"),
        ("fn f(q: qubit) -> qubit expect same as g { return q; } fn g(a: qubit, b: qubit) -> qubit { return a; }", "'f' takes 1 qubit, but 'g' takes 2 qubits"),
        ("fn f(q: qubit) -> qubit expect same as g { return q; } fn g(q: qubit) -> cbit { return measure(q); }", "'f' results in 1 qubit, but 'g' results in 1 bit"),
        ("fn f(q: qubit) -> qubit expect same as input { return q; } fn input(q: qubit) -> qubit { return q; }", "the function 'input'"),
    ] {
        fails(functions, &[message, "hint: "]);
    }
}

/// `%` is only a token for promises.
#[test]
fn percent_is_not_an_operator() {
    let errors = Compiler::compile("fn main() -> int { return 7 % 2; }").unwrap_err();
    assert!(errors[0].contains("found '%'"), "{:?}", errors);
}

// -------------------------------------------------------------------- reports

/// The status and line of every promise, also when the build fails.
fn reports(functions: &str) -> (bool, Vec<(PromiseStatus, usize)>) {
    let source = format!("{}{}", functions, MAIN);
    let (result, reports) = Compiler::build_with_reports(&source, false);
    let reports = reports.iter().map(|r| (r.status, r.span.line));
    (result.is_ok(), reports.collect())
}

#[test]
fn every_promise_is_reported() {
    use PromiseStatus::*;
    let zeros = "0".repeat(21);
    let good = "fn good(q: qubit) -> qubit given 0 expect 1: 100% given 1 expect 0: 100% { X(q); return q; }";
    let large = format!(
        "fn large() -> qreg[21] expect {zeros}: 100% {{ qreg q[21] = |{zeros}>; return q; }}"
    );
    let bad = "fn bad(q: qubit) -> qubit given 0 expect 1: 100% { return q; }";
    let invalid = "fn invalid(n: int, q: qubit) -> qubit given 0, n = 0 expect 0: 100% { RX(1 / n, q); return q; }";

    let source = [good, &large].join("\n");
    let expected = vec![(Kept, 1), (Kept, 1), (Unchecked, 2)];
    assert_eq!(reports(&source), (true, expected));
    // An error does not hide what came before or after it.
    let source = [bad, good, invalid, &large].join("\n");
    let expected = vec![
        (Broken, 1),
        (Kept, 2),
        (Kept, 2),
        (Invalid, 3),
        (Unchecked, 4),
    ];
    assert_eq!(reports(&source), (false, expected));
    // Without a correct circuit there is nothing to check.
    let source = format!("{}\nfn wrong() {{ foo(); }}", good);
    assert_eq!(reports(&source), (false, vec![]));
}

#[test]
fn the_circuit_does_not_depend_on_promises() {
    let source = format!("{}{}", gate("given 0 expect 1: 100%", ""), MAIN);
    assert!(Compiler::build(&source, false).is_err());
    assert!(Compiler::circuit(&source).is_ok());
    assert!(Compiler::circuit("fn main() -> int { foo(); return 0; }").is_err());
}
