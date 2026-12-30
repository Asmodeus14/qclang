//! The JSON that the playground gets. The same tests run natively and in WebAssembly:
//!
//! ```bash
//! cargo test
//! cargo test --release --target wasm32-unknown-unknown    # needs Node and wasm-bindgen-cli
//! ```
use qclang_wasm::{check, run, MAX_AMPLITUDES, MAX_BRANCHES, MAX_OUTCOMES};
use serde_json::{json, Value};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const BELL: &str = "fn bell(a: qubit, b: qubit) -> (qubit, qubit)
    given 00 expect 00: 50%, 11: 50%
{
    H(a);
    CNOT(a, b);
    return (a, b);
}
fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    let pair: (qubit, qubit) = bell(a, b);
    cbit first = measure(pair.0);
    cbit second = measure(pair.1);
    return 0;
}
";

/// What an editor would mark: JavaScript counts UTF-16 units.
fn marked(source: &str, place: &Value) -> String {
    let units: Vec<u16> = source.encode_utf16().collect();
    let at = |name: &str| place[name].as_u64().expect("a position") as usize;
    String::from_utf16(&units[at("start")..at("end")]).expect("whole characters")
}

fn main_with(body: &str) -> String {
    format!("fn main() -> int {{ {body} return 0; }}")
}

fn close(value: &Value, expected: f64) -> bool {
    (value.as_f64().expect("a number") - expected).abs() < 1e-12
}

#[test]
fn a_correct_program_has_qasm_and_kept_promises() {
    let result = check(BELL);
    assert_eq!(result["ok"], true);
    let qasm = result["qasm"].as_str().unwrap();
    assert!(qasm.contains("OPENQASM 3.0;") && qasm.contains("cx a[0], b[0];"));
    assert_eq!(result["promises_kept"], 1);
    assert_eq!(result["promises_skipped"], 0);
    assert_eq!(result["diagnostics"], json!([]));
    let promise = &result["promises"][0];
    assert_eq!(promise["function"], "bell");
    assert_eq!(promise["status"], "kept");
    assert_eq!(promise["line"], 2);
    assert_eq!(promise["text"], "given 00 expect 00: 50%, 11: 50%");
    assert_eq!(marked(BELL, promise), promise["text"]);
}

#[test]
fn a_broken_promise_has_every_field() {
    let source = BELL.replace("    H(a);\n", "");
    let result = check(&source);
    assert_eq!(result["ok"], false);
    assert_eq!(result["qasm"], Value::Null);
    assert_eq!(result["promises_kept"], 0);
    assert_eq!(result["promises"][0]["status"], "broken");
    let text = "error[promise]: 'bell' does not do what it promises
 --> main.qc:2:5
  |
2 |     given 00 expect 00: 50%, 11: 50%
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  |
  = given:    00
  = expected: 00: 50%, 11: 50%
  = actual:   00: 100%
  = hint:     look for a missing, extra or swapped gate in the function, or correct the promise
";
    let expected = json!([{
        "severity": "error",
        "kind": "promise",
        "message": "'bell' does not do what it promises",
        "file": "main.qc",
        "line": 2, "col": 5, "length": 32, "start": 50, "end": 82,
        "given": "00",
        "expected": "00: 50%, 11: 50%",
        "actual": "00: 100%",
        "when": null,
        "hint": "Look for a missing, extra or swapped gate in the function, or correct the promise",
        "related": [],
        "text": text,
    }]);
    assert_eq!(result["diagnostics"], expected);
}

#[test]
fn the_library_is_part_of_the_compiler() {
    let source = "import std::states;
import std::gates as more;

fn main() -> int {
    qreg q[3] = |000>;
    states::ghz3(q);
    more::ccz(q[0], q[1], q[2]);
    return 0;
}
";
    let result = check(source);
    assert_eq!(result["ok"], true, "{result}");
    let gates =
        "\nh q[0];\ncx q[0], q[1];\ncx q[1], q[2];\nh q[2];\nccx q[0], q[1], q[2];\nh q[2];\n";
    assert!(result["qasm"].as_str().unwrap().ends_with(gates));
    // Its promises are not those of the program.
    assert_eq!(result["promises"], json!([]));
    let state = &run(source)["branches"][0]["state"];
    assert_eq!(state[0]["digits"], "000");
    assert_eq!(state[1]["digits"], "111");
    assert!(close(&state[1]["re"], -0.5f64.sqrt()), "{state}");
}

#[test]
fn another_file_cannot_be_imported() {
    let source = main_with("").replacen("fn", "import \"lib/adders.qc\";\nfn", 1);
    for result in [check(&source), run(&source)] {
        assert_eq!(result["ok"], false);
        let errors = result["diagnostics"].as_array().unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0]["kind"], "import");
        assert_eq!(errors[0]["message"], "The playground has only one file");
        let hint = "Copy the functions into this program. `import std::...` works";
        assert_eq!(errors[0]["hint"], hint);
        assert_eq!(marked(&source, &errors[0]), "\"lib/adders.qc\"");
    }
}

/// An editor must not mark the lines of another file in the program.
#[test]
fn every_place_names_its_file() {
    let source = "import std::gates;
fn main() -> int { qreg q[3] = |000>; gates::_ccz_by_phases(q[0], q[1], q[2]); return 0; }";
    let error = &check(source)["diagnostics"][0];
    assert_eq!(error["file"], "main.qc");
    assert_eq!(marked(source, error), "gates::_ccz_by_phases");
    let other = &error["related"][0];
    assert_eq!(other["file"], "std/gates.qc");
    assert_eq!(other["label"], "without `pub`");
    let library = include_str!("../../std/gates.qc");
    assert!(marked(library, other).starts_with("fn _ccz_by_phases("));
    assert!(error["text"]
        .as_str()
        .unwrap()
        .contains(" ::: std/gates.qc:"));

    // Too large to simulate, which is noticed at a gate inside the library.
    let source = "import std::states;
fn main() -> int { qreg q[3] = |000>; states::ghz3(q); qreg more[30]; H(more); return 0; }";
    let result = run(source);
    assert_eq!(result["ok"], false, "{result}");
    let error = &result["diagnostics"][0];
    let file = error["file"].as_str();
    assert!(
        matches!(file, None | Some("main.qc" | "std/states.qc")),
        "{error}"
    );
}

#[test]
fn every_promise_has_its_own_status() {
    let zeros = "0".repeat(21);
    let source = format!(
        "fn one(q: qubit) -> qubit given 0 expect 1: 100% {{ X(q); return q; }}
fn two(q: qubit) -> qubit given 0 expect 1: 100% {{ return q; }}
fn three() -> qreg[21] expect {zeros}: 100% {{ qreg q[21] = |{zeros}>; return q; }}
fn four(n: int, q: qubit) -> qubit given 0, n = 0 expect 0: 100% {{ RX(1 / n, q); return q; }}
fn main() -> int {{ return 0; }}"
    );
    let result = check(&source);
    let promises = result["promises"].as_array().unwrap();
    let statuses = promises.iter().map(|p| [&p["function"], &p["status"]]);
    let expected = [
        ["one", "kept"],
        ["two", "broken"],
        ["three", "skipped"],
        ["four", "invalid"],
    ];
    assert_eq!(json!(statuses.collect::<Vec<_>>()), json!(expected));
    // One broken promise does not hide the others.
    assert_eq!(result["promises_kept"], 1);
    assert_eq!(result["promises_skipped"], 1);
}

#[test]
fn a_skipped_promise_is_a_warning() {
    let zeros = "0".repeat(21);
    let source = format!(
        "fn big() -> qreg[21] expect {zeros}: 100% {{ qreg q[21] = |{zeros}>; return q; }}
fn main() -> int {{ return 0; }}"
    );
    let result = check(&source);
    assert_eq!(result["ok"], true);
    assert_eq!(result["promises_skipped"], 1);
    assert_eq!(result["diagnostics"][0]["severity"], "warning");
    assert_eq!(result["diagnostics"][0]["kind"], "promise");
}

#[test]
fn positions_fit_an_editor() {
    // The emoji is one character, but two units in JavaScript. `é` is one of each.
    let source = main_with("/* 🙂é */ qubit q = |0>; cbit c = measure(q); H(q);");
    let error = &check(&source)["diagnostics"][0];
    assert_eq!(error["kind"], "ownership");
    assert_eq!(marked(&source, error), "q");
    assert_eq!(error["length"], 1);
    // One unit more than `col - 1`.
    assert_eq!(error["start"], error["col"]);
    let related = &error["related"][0];
    assert_eq!(related["label"], "measured here");
    assert_eq!(marked(&source, related), "q");
}

#[test]
fn an_error_before_the_promises_leaves_them_out() {
    let result = check(&BELL.replace("CNOT(a, b)", "CNOT(a, a)"));
    assert_eq!(result["ok"], false);
    assert_eq!(result["promises"], json!([]));
    assert_eq!(result["promises_kept"], 0);
}

#[test]
fn an_empty_program_is_an_error_with_a_place() {
    let error = &check("")["diagnostics"][0];
    assert_eq!((&error["line"], &error["col"]), (&json!(1), &json!(1)));
    assert_eq!((&error["start"], &error["end"]), (&json!(0), &json!(0)));
    assert_eq!(error["length"], 1);
}

#[test]
fn too_much_nesting_is_an_error_and_no_crash() {
    for (inner, message) in [
        ("(".repeat(20_000), "nested more than 200 levels"),
        ("- ".repeat(20_000), "nested more than 200 levels"),
        ("1 + ".repeat(20_000), "more than 1000 operators"),
    ] {
        let errors = errors_of(main_with(&format!("let x: int = {inner}1;")));
        let errors = errors.as_array().unwrap();
        assert_eq!(errors.len(), 1);
        assert!(errors[0]["message"].as_str().unwrap().contains(message));
        assert_eq!(errors[0]["line"], 1);
    }
}

/// Everything that the limits allow has to fit on the stack, which is small in WebAssembly.
#[test]
fn the_deepest_allowed_programs_compile() {
    let parens = format!("let x: int = {}1{};", "(".repeat(198), ")".repeat(198));
    let signs = format!("let x: int = {}1;", "- ".repeat(190));
    let sum = format!("let x: int = 1{};", " + 1".repeat(1000));
    let blocks = format!("{}{}", "if (true) { ".repeat(190), "} ".repeat(190));
    let logic = format!("let x: bool = true{};", " && true".repeat(1000));
    let nested = format!(
        "let x: bool = {}true{};",
        "(false || ".repeat(190),
        ")".repeat(190)
    );
    for body in [parens, signs, sum, blocks, logic, nested] {
        assert_eq!(errors_of(main_with(&body)), json!([]), "{}", &body[..40]);
    }

    // The same in the last of many calls, which adds up.
    let chain = |blocks: usize, last: &str| {
        let (open, close) = ("if (true) { ".repeat(blocks), "} ".repeat(blocks));
        let mut source = format!("fn f0(q: qubit) -> qubit {{ H(q); {last} return q; }}\n");
        for i in 1..=62 {
            let call = format!("let r: qubit = f{}(q); return r;", i - 1);
            source += &format!("fn f{i}(q: qubit) -> qubit {{ {open}{call} {close}return q; }}\n");
        }
        let main = "qubit q = |0>; let r: qubit = f62(q); cbit c = measure(r);";
        source + &main_with(main)
    };
    let sum = format!("let x: int = 1{};", " + 1".repeat(1000));
    assert_eq!(errors_of(chain(6, &sum)), json!([]));
    let logic = format!("let x: bool = true{};", " && true".repeat(1000));
    assert_eq!(errors_of(chain(6, &logic)), json!([]));
    let errors = errors_of(chain(60, ""));
    let message = errors[0]["message"].as_str().unwrap();
    assert!(message.contains("nested too deeply"), "{message}");
}

/// A build without optimization needs a larger stack than a test has. So does the command line.
#[cfg(not(target_arch = "wasm32"))]
fn errors_of(source: String) -> Value {
    let thread = std::thread::Builder::new().stack_size(64 << 20);
    let compile = move || check(&source)["diagnostics"].clone();
    thread.spawn(compile).unwrap().join().expect("no crash")
}

#[cfg(target_arch = "wasm32")]
fn errors_of(source: String) -> Value {
    check(&source)["diagnostics"].clone()
}

#[test]
fn a_measured_pair_has_two_outcomes() {
    let result = run(BELL);
    assert_eq!(result["ok"], true);
    assert_eq!(
        (&result["bit_count"], &result["outcome_count"]),
        (&json!(2), &json!(2))
    );
    for (i, bits) in ["00", "11"].iter().enumerate() {
        let outcome = &result["outcomes"][i];
        assert_eq!(outcome["bits"], *bits);
        assert!(close(&outcome["probability"], 0.5));
        let branch = &result["branches"][i];
        assert_eq!(
            (&branch["bits"], &branch["qubits"]),
            (&json!(bits), &json!([]))
        );
    }
}

#[test]
fn qubits_that_are_not_measured_keep_a_state() {
    let result = run(&main_with(
        "qubit a = |0>; qubit b = |1>; H(a); S(b); CNOT(a, b); qubit c = |1>; cbit m = measure(c);",
    ));
    assert_eq!(result["branch_count"], 1);
    let branch = &result["branches"][0];
    assert_eq!(
        (&branch["bits"], &branch["qubits"]),
        (&json!("1"), &json!(["a", "b"]))
    );
    let state = branch["state"].as_array().unwrap();
    let labels: Vec<_> = state.iter().map(|a| &a["digits"]).collect();
    // `a` is the digit on the left. Impossible results are left out.
    assert_eq!(json!(labels), json!(["01", "10"]));
    for amplitude in state {
        assert!(close(&amplitude["re"], 0.0));
        assert!(close(&amplitude["im"], std::f64::consts::FRAC_1_SQRT_2));
        assert!(close(&amplitude["probability"], 0.5));
    }
}

/// Two branches with the same bits are one outcome, and what is left has length 1 in each.
#[test]
fn a_measured_if_has_one_branch_for_each_way() {
    let result = run(&main_with(
        "qubit a = |0>; qubit b = |0>; H(a); cbit c = measure(a); if (c == 1) { X(b); }",
    ));
    assert_eq!(result["branch_count"], 2);
    for (i, digit) in ["0", "1"].iter().enumerate() {
        let branch = &result["branches"][i];
        assert_eq!(branch["bits"], *digit);
        assert!(close(&branch["probability"], 0.5));
        assert_eq!(branch["state"][0]["digits"], *digit);
        assert!(close(&branch["state"][0]["probability"], 1.0));
    }
}

#[test]
fn long_lists_are_cut_and_say_so() {
    let zeros = "0".repeat(10);
    let register = format!("qreg q[10] = |{zeros}>; for i in range(0, 10) {{ H(q[i]); }}");
    let state = &run(&main_with(&register))["branches"][0];
    assert_eq!(state["amplitude_count"], 1024);
    assert_eq!(state["state"].as_array().unwrap().len(), MAX_AMPLITUDES);

    let bits = "mut cbit c[10]; for i in range(0, 10) { c[i] = measure(q[i]); }";
    let result = run(&main_with(&format!("{register} {bits}")));
    assert_eq!(
        (&result["outcome_count"], &result["branch_count"]),
        (&json!(1024), &json!(1024))
    );
    assert_eq!(result["outcomes"].as_array().unwrap().len(), MAX_OUTCOMES);
    assert_eq!(result["branches"].as_array().unwrap().len(), MAX_BRANCHES);
}

/// The most likely results stay, also when they come last.
#[test]
fn the_most_likely_outcomes_are_shown() {
    let zeros = "0".repeat(10);
    let turn = "qreg q[10] = |{}>; for i in range(0, 10) { RX(2.0, q[i]); }".replace("{}", &zeros);
    let bits = "mut cbit c[10]; for i in range(0, 10) { c[i] = measure(q[i]); }";
    let result = run(&main_with(&format!("{turn} {bits}")));
    let outcomes = result["outcomes"].as_array().unwrap();
    let bits: Vec<&str> = outcomes
        .iter()
        .map(|o| o["bits"].as_str().unwrap())
        .collect();
    assert_eq!(bits.last(), Some(&"1111111111"));
    assert!(!bits.contains(&zeros.as_str()));
    assert!(bits.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn a_broken_promise_does_not_stop_the_simulation() {
    let result = run(&BELL.replace("    H(a);\n", ""));
    assert_eq!(result["ok"], true);
    assert_eq!(result["outcomes"][0]["bits"], "00");
}

#[test]
fn programs_that_cannot_run_say_why() {
    let result = run(&main_with("qubit q = |0>; H(p);"));
    assert_eq!(result["ok"], false);
    assert_eq!(result["diagnostics"][0]["kind"], "semantic");

    let zeros = "0".repeat(21);
    let result = run(&main_with(&format!("qreg q[21] = |{zeros}>; H(q[0]);")));
    assert_eq!(result["ok"], false);
    let error = &result["diagnostics"][0];
    assert_eq!(
        (&error["kind"], &error["line"]),
        (&json!("circuit"), &json!(1))
    );
    assert!(
        error["message"].as_str().unwrap().contains("limit"),
        "{error}"
    );
}
