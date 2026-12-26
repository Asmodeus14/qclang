//! The QCLang compiler, promise checker and exact simulator for JavaScript.
//!
//! [`check`] and [`run`] return JSON and work on every target, so that the tests can compare them.
//! The exported functions, [`check_and_compile`] and [`simulate`], return the same as plain
//! JavaScript objects. Their TypeScript types are in `types.d.ts`.
//!
//! Both can take seconds for 20 qubits, so a page should call them from a worker.

use qclang_compiler::ast::Span;
use qclang_compiler::diagnostic::{Diagnostic, Phase, Severity, SourceMap};
use qclang_compiler::promise::{PromiseCounts, PromiseReport, PromiseStatus};
use qclang_compiler::statevector::{self, Branch, SimError};
use qclang_compiler::Compiler;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

/// The name that diagnostics show for the source.
const FILE: &str = "main.qc";

/// The longest lists that [`run`] returns. 20 measured qubits have a million results.
pub const MAX_OUTCOMES: usize = 256;
pub const MAX_BRANCHES: usize = 64;
pub const MAX_AMPLITUDES: usize = 256;

/// Amplitudes with a smaller square are rounding noise, as in the simulator.
const NOISE: f64 = 1e-20;

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = include_str!("types.d.ts");

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = JSON)]
    fn parse(text: &str) -> JsValue;
}

/// Turn a crash of the compiler into a JavaScript error that says what happened.
#[wasm_bindgen(start)]
fn start() {
    std::panic::set_hook(Box::new(|info| {
        wasm_bindgen::throw_str(&format!("The compiler crashed: {info}"))
    }));
}

/// Check a program and its promises, and compile it to OpenQASM 3.
#[wasm_bindgen(unchecked_return_type = "CheckResult")]
pub fn check_and_compile(source: &str) -> JsValue {
    parse(&check(source).to_string())
}

/// What `main` does, exactly. Promises are not checked here.
#[wasm_bindgen(unchecked_return_type = "SimulateResult")]
pub fn simulate(source: &str) -> JsValue {
    parse(&run(source).to_string())
}

/// See [`check_and_compile`].
pub fn check(source: &str) -> Value {
    let (result, reports) = Compiler::build_with_reports(source, false);
    let counts = PromiseCounts::of(&reports);
    let (qasm, diagnostics) = match result {
        Ok(done) => (Some(done.qasm), done.warnings),
        Err(errors) => (None, errors),
    };
    let map = SourceMap::new(source);
    let promises = reports.iter().map(|r| promise(r, source, &map));
    json!({
        "ok": qasm.is_some(),
        "qasm": qasm,
        "promises_kept": counts.kept,
        "promises_skipped": counts.unchecked,
        "promises": promises.collect::<Vec<_>>(),
        "diagnostics": all(&diagnostics, source),
    })
}

/// See [`simulate`].
pub fn run(source: &str) -> Value {
    let module = match Compiler::circuit(source) {
        Ok(module) => module,
        Err(errors) => return json!({ "ok": false, "diagnostics": all(&errors, source) }),
    };
    let branches = match statevector::simulate(&module) {
        Ok(branches) => branches,
        Err(error) => {
            return json!({ "ok": false, "diagnostics": all(&[not_simulated(error)], source) })
        }
    };
    let main = module.functions.iter().find(|f| f.name == "main");
    let names: HashMap<usize, &str> = main
        .into_iter()
        .flat_map(|main| &main.qubit_names)
        .map(|(qubit, name)| (qubit.0, name.as_str()))
        .collect();

    // Branches are ordered by their bits, so equal ones are next to each other.
    let mut outcomes: Vec<(&[bool], f64)> = Vec::new();
    for branch in &branches {
        match outcomes.last_mut() {
            Some((bits, probability)) if *bits == branch.bits => *probability += branch.probability,
            _ => outcomes.push((&branch.bits, branch.probability)),
        }
    }
    let (outcome_count, branch_count) = (outcomes.len(), branches.len());
    let outcomes = most_likely(outcomes, MAX_OUTCOMES, |(_, probability)| *probability);
    let shown = most_likely(branches.iter().collect(), MAX_BRANCHES, |b| b.probability);
    let outcomes = outcomes
        .iter()
        .map(|(bits, probability)| json!({ "bits": digits(bits), "probability": probability }));
    json!({
        "ok": true,
        "bit_count": branches.first().map_or(0, |b| b.bits.len()),
        "outcomes": outcomes.collect::<Vec<_>>(),
        "outcome_count": outcome_count,
        "branches": shown.iter().map(|b| branch(b, &names)).collect::<Vec<_>>(),
        "branch_count": branch_count,
    })
}

fn branch(branch: &Branch, names: &HashMap<usize, &str>) -> Value {
    let (qubits, state) = branch.remaining();
    let state: Vec<_> = state
        .into_iter()
        .enumerate()
        .filter(|(_, a)| a.norm_sqr() > NOISE)
        .collect();
    let amplitude_count = state.len();
    let state = most_likely(state, MAX_AMPLITUDES, |(_, a)| a.norm_sqr());
    let width = qubits.len();
    let state = state.iter().map(|(label, a)| {
        let digits: Vec<bool> = (0..width).rev().map(|k| label >> k & 1 == 1).collect();
        json!({
            "digits": self::digits(&digits),
            "re": a.re,
            "im": a.im,
            "probability": a.norm_sqr(),
        })
    });
    let name = |q: &usize| match names.get(q) {
        Some(name) => name.to_string(),
        None => format!("q[{q}]"),
    };
    json!({
        "bits": digits(&branch.bits),
        "probability": branch.probability,
        "qubits": qubits.iter().map(name).collect::<Vec<_>>(),
        "state": state.collect::<Vec<_>>(),
        "amplitude_count": amplitude_count,
    })
}

/// `01` for `[false, true]`.
fn digits(bits: &[bool]) -> String {
    bits.iter().map(|b| if *b { '1' } else { '0' }).collect()
}

/// At most `max` of `items`, in the order that they have.
fn most_likely<T>(items: Vec<T>, max: usize, probability: impl Fn(&T) -> f64) -> Vec<T> {
    if items.len() <= max {
        return items;
    }
    let mut items: Vec<(usize, T)> = items.into_iter().enumerate().collect();
    items.sort_by(|(_, a), (_, b)| probability(b).total_cmp(&probability(a)));
    items.truncate(max);
    items.sort_by_key(|(place, _)| *place);
    items.into_iter().map(|(_, item)| item).collect()
}

fn not_simulated(error: SimError) -> Diagnostic {
    let hint = if error.too_large {
        "Use fewer qubits or gates. The program can still be compiled and run elsewhere"
    } else {
        "The program compiles, but the simulator cannot run it"
    };
    let span = error.loc.map(Span::from).unwrap_or_default();
    Diagnostic {
        span: error.loc.map(Span::from),
        ..Diagnostic::error(Phase::Lowering, &span, error.message, hint)
    }
}

fn promise(report: &PromiseReport, source: &str, map: &SourceMap) -> Value {
    let status = match report.status {
        PromiseStatus::Kept => "kept",
        PromiseStatus::Broken => "broken",
        PromiseStatus::Unchecked => "skipped",
        PromiseStatus::Invalid => "invalid",
    };
    let mut fields = place(Some(&report.span), source, map);
    fields.insert("function".into(), json!(report.function));
    fields.insert("status".into(), json!(status));
    fields.insert(
        "text".into(),
        json!(source[map.mark(&report.span).range].trim_end()),
    );
    Value::Object(fields)
}

fn all(diagnostics: &[Diagnostic], source: &str) -> Vec<Value> {
    let map = SourceMap::new(source);
    let one = |d: &Diagnostic| {
        let note = |name| {
            d.notes
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, text)| text)
        };
        let related = d.related.iter().map(|(span, label)| {
            let mut fields = place(Some(span), source, &map);
            fields.insert("label".into(), json!(label));
            Value::Object(fields)
        });
        let severity = match d.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        let mut fields = place(d.span.as_ref(), source, &map);
        for (name, value) in [
            ("severity", json!(severity)),
            ("kind", json!(d.phase.tag())),
            ("message", json!(d.message)),
            ("given", json!(note("given"))),
            ("expected", json!(note("expected"))),
            ("actual", json!(note("actual"))),
            ("when", json!(note("when"))),
            ("hint", json!(d.hint)),
            ("related", related.collect()),
            ("text", json!(d.render_plain(source, FILE))),
        ] {
            fields.insert(name.into(), value);
        }
        Value::Object(fields)
    };
    diagnostics.iter().map(one).collect()
}

/// Where something is: for people (`line`, `col` and `length`, in characters, as in the text) and
/// for an editor (`start` and `end`, in UTF-16 units from the start, as JavaScript counts).
fn place(span: Option<&Span>, source: &str, map: &SourceMap) -> Map<String, Value> {
    let mark = span.map(|span| map.mark(span));
    let units = |end: usize| source[..end].encode_utf16().count();
    let fields = [
        ("line", mark.as_ref().map(|m| m.line)),
        ("col", mark.as_ref().map(|m| m.column)),
        (
            "length",
            mark.as_ref()
                .map(|m| source[m.range.clone()].chars().count().max(1)),
        ),
        ("start", mark.as_ref().map(|m| units(m.range.start))),
        ("end", mark.as_ref().map(|m| units(m.range.end))),
    ];
    let fields = fields.map(|(name, value)| (name.to_string(), json!(value)));
    fields.into_iter().collect()
}
