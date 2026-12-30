//! Checks what functions promise (`given ... expect ...`), on every build.
//!
//! ```text
//! fn bell(a: qubit, b: qubit) -> (qubit, qubit)
//!     given 00 expect 00: 50%, 11: 50%
//! { ... }
//! ```
//!
//! Each promise gets its own circuit ([`QirBuilder::build_trial`]) that is simulated exactly, before
//! the optimizer runs. The function does not have to be called anywhere.
//!
//! * **Percentages** are added up over all measurement results.
//! * **An exact state** must come out whatever the measurements give.
//! * **`same as`** compares everything that can be observed: the probability of each returned bit,
//!   and the returned qubits as a density matrix.
//!
//! `given any` makes each input half of an entangled pair. The state of all pairs together then
//! describes the function completely (the Choi state), so one check covers every input, including
//! superpositions and inputs that are entangled with something else.
//!
//! A promise is kept, broken (an error), or not checked because the circuit is too large. The last
//! one is always reported as a warning.

use crate::ast::{
    Decimal, Expect, Expr, Function, Given, Percentage, Program, Promise, Span, Term, Type,
};
use crate::diagnostic::{Diagnostic, Phase};
use crate::qir::analysis::QirAnalyzer;
use crate::qir::builder::trial::{
    is_setting, result_is_params, type_parts, Part, Trial, TrialError, TrialInput,
};
use crate::qir::builder::QirBuilder;
use crate::qir::{BitState, QirBlock, QirOp};
use crate::semantics::TypeRegistry;
use crate::statevector::{
    probabilities, simulate, Amplitude, Branch, Wire, MAX_QUBITS, MAX_STEPS, TOLERANCE,
};
use std::collections::BTreeMap;

/// How one promise turned out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromiseStatus {
    Kept,
    /// The function does something else.
    Broken,
    /// Too large to simulate. There is a warning.
    Unchecked,
    /// It could not be checked, because the function does not compile with the given values or the
    /// promise makes no sense for it. There is an error.
    Invalid,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PromiseReport {
    pub function: String,
    pub span: Span,
    pub status: PromiseStatus,
}

/// How the promises of a program turned out. A broken one is an error.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PromiseCounts {
    pub kept: usize,
    /// Too large to simulate. Each one has a warning.
    pub unchecked: usize,
}

impl PromiseCounts {
    pub fn of(reports: &[PromiseReport]) -> Self {
        let count = |status| reports.iter().filter(|r| r.status == status).count();
        Self {
            kept: count(PromiseStatus::Kept),
            unchecked: count(PromiseStatus::Unchecked),
        }
    }
}

impl std::fmt::Display for PromiseCounts {
    /// `2 promises kept, 1 not checked`, or nothing if there are none.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.kept, self.unchecked) {
            (0, 0) => Ok(()),
            (kept, 0) => write!(f, "{} kept", count(kept, "promise")),
            (0, unchecked) => write!(f, "{} not checked", count(unchecked, "promise")),
            (kept, unchecked) => {
                write!(
                    f,
                    "{} kept, {} not checked",
                    count(kept, "promise"),
                    unchecked
                )
            }
        }
    }
}

// ------------------------------------------------------------------------- form

/// Everything about the promises of `function` that is wrong whatever the function does.
///
/// The types of `name = value` are checked by the semantic analyzer. `externals` are the functions
/// of other files that this one can use.
pub fn check_form(
    function: &Function,
    program: &Program,
    externals: &[Function],
    types: &TypeRegistry,
) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    for promise in &function.promises {
        let form = promise_form(promise, function, program, externals, types);
        if let Err((message, hint)) = form {
            errors.push(Diagnostic::error(
                Phase::Analyzer,
                &promise.span,
                message,
                hint,
            ));
        }
    }
    errors
}

type Form<T> = Result<T, (String, String)>;

fn wrong<T>(message: impl Into<String>, hint: impl Into<String>) -> Form<T> {
    Err((message.into(), hint.into()))
}

fn promise_form(
    promise: &Promise,
    function: &Function,
    program: &Program,
    externals: &[Function],
    types: &TypeRegistry,
) -> Form<()> {
    let name = &function.name;
    if name == "main" {
        return wrong(
            "`main` cannot have a promise, because it returns no qubits or bits",
            "Move the circuit into a function that returns its result, and put the promise there",
        );
    }

    let inputs = input_parts(function, types);
    for param in &function.params {
        let parts = type_parts(&param.ty, types);
        if !is_setting(&param.ty, types) && parts.iter().any(|p| matches!(p, Part::Value(_))) {
            return wrong(
                format!(
                    "A promise cannot give a value to '{}', which holds more than qubits and bits",
                    param.name
                ),
                "Pass the numbers as separate parameters",
            );
        }
    }
    let missing = function.params.iter().find(|p| {
        is_setting(&p.ty, types) && !promise.values.iter().any(|(name, _, _)| *name == p.name)
    });
    if let Some(param) = missing {
        let digits = match inputs.len() {
            0 => String::new(),
            n => format!("{}, ", "0".repeat(n.min(MAX_QUBITS))),
        };
        return wrong(
            format!("The promise does not say which value '{}' has", param.name),
            format!(
                "Add it to the input: `given {}{} = ...`",
                digits, param.name
            ),
        );
    }

    let example = "0".repeat(inputs.len().clamp(1, MAX_QUBITS));
    let same = matches!(promise.expect, Expect::SameAs(..) | Expect::SameAsInput);
    match &promise.given {
        Some(_) if inputs.is_empty() => {
            return wrong(
                format!("'{}' takes no qubits or bits, so there is no input", name),
                if function.params.is_empty() {
                    "Leave out `given` and start with `expect`"
                } else {
                    "Only give the values of its parameters: `given name = value expect ...`"
                },
            );
        }
        Some(Given::Digits(digits)) if digits.len() != inputs.len() => {
            return wrong(
                format!(
                    "The input has {}, but '{}' takes {}",
                    count(digits.len(), "digit"),
                    name,
                    describe_parts(&inputs)
                ),
                format!("Use one digit for each, as in `given {}`", example),
            );
        }
        None if !inputs.is_empty() && !same => {
            return wrong(
                "The promise does not say which input it is about",
                format!("Start with the input: `given {} expect ...`", example),
            );
        }
        _ => {}
    }
    let any = promise.given == Some(Given::Any);

    let outputs = output_parts(function, types);
    if outputs.is_empty() && !same {
        return wrong(
            format!("'{}' has no qubits or bits as a result", name),
            "Return the qubits or measurement results that the promise is about",
        );
    }
    if promise.exactly && inputs.iter().chain(&outputs).any(|p| *p == Part::Bit) {
        return wrong(
            "`exactly` is about functions that can be used inside a controlled gate, and those take and return only qubits",
            "Leave out `exactly`",
        );
    }

    match &promise.expect {
        Expect::Percent(list) => {
            if promise.exactly {
                return wrong(
                    "`exactly` needs a state, because percentages do not depend on the phase",
                    "Leave out `exactly`, or expect a state such as `|00> + |11>`",
                );
            }
            if any {
                return wrong(
                    "The percentages depend on the input, so they cannot hold for `given any`",
                    format!(
                        "Name one input, as in `given {}`, or compare with another function: `expect same as other_fn`",
                        example
                    ),
                );
            }
            let digits: Vec<_> = list.iter().map(|p| &p.digits).collect();
            check_labels(&digits, &outputs, function)?;
            check_total(list)
        }
        Expect::State(terms) => {
            if outputs.contains(&Part::Bit) {
                return wrong(
                    format!(
                        "'{}' returns measurement results, which have no state",
                        name
                    ),
                    "Use percentages instead, as in `0: 50%, 1: 50%`",
                );
            }
            if promise.exactly && any {
                return wrong(
                    "A function without measurements cannot give the same state for every input",
                    "Name one input, or use `given any expect exactly same as other_fn`",
                );
            }
            let digits: Vec<_> = terms.iter().map(|t| &t.digits).collect();
            check_labels(&digits, &outputs, function)?;
            Target::new(terms).map(|_| ())
        }
        Expect::SameAsInput => {
            if program.functions.iter().any(|f| f.name == "input") {
                return wrong(
                    "`same as input` could mean the input or the function 'input'",
                    "Rename the function 'input'",
                );
            }
            if inputs != outputs {
                return wrong(
                    format!(
                        "'{}' takes {} but results in {}, so they cannot be the same",
                        name,
                        describe_parts(&inputs),
                        describe_parts(&outputs)
                    ),
                    "`same as input` needs one output for each input",
                );
            }
            Ok(())
        }
        Expect::SameAs(other, _) => {
            let mut all = program.functions.iter().chain(externals);
            let Some(other) = all.find(|f| f.name == *other) else {
                return wrong(
                    format!("There is no function '{}' to compare with", other),
                    "Write `same as input`, or `same as` and the name of a function",
                );
            };
            if other.name == *name || other.name == "main" {
                return wrong(
                    format!("'{}' cannot be compared with '{}'", name, other.name),
                    "Compare with another function that takes the same input",
                );
            }
            let settings = |f: &Function| -> Vec<Type> {
                f.params
                    .iter()
                    .filter(|p| is_setting(&p.ty, types))
                    .filter_map(|p| types.resolve_type(&p.ty).ok())
                    .collect()
            };
            let result = |f: &Function| (output_parts(f, types), returned_values(f, types));
            for (what, mine, theirs) in [
                (
                    "takes",
                    describe_input(&inputs, &settings(function)),
                    describe_input(&input_parts(other, types), &settings(other)),
                ),
                (
                    "results in",
                    describe_input(&result(function).0, &result(function).1),
                    describe_input(&result(other).0, &result(other).1),
                ),
            ] {
                if mine != theirs {
                    return wrong(
                        format!(
                            "'{}' {} {}, but '{}' {} {}",
                            name, what, mine, other.name, what, theirs
                        ),
                        "Two functions can only be the same if they take and return the same",
                    );
                }
            }
            Ok(())
        }
    }
}

fn input_parts(function: &Function, types: &TypeRegistry) -> Vec<Part> {
    let params = function.params.iter();
    params
        .flat_map(|p| type_parts(&p.ty, types))
        .filter(|part| !matches!(part, Part::Value(_)))
        .collect()
}

/// The qubits and bits of the result: first the `inout` parameters, then the returned value.
fn output_parts(function: &Function, types: &TypeRegistry) -> Vec<Part> {
    if result_is_params(function, types) {
        let mut parts = input_parts(function, types);
        parts.retain(|part| *part == Part::Qubit);
        return parts;
    }
    let inout = function.params.iter().filter(|p| p.inout).map(|p| &p.ty);
    inout
        .chain([&function.return_type])
        .flat_map(|ty| type_parts(ty, types))
        .filter(|part| !matches!(part, Part::Value(_)))
        .collect()
}

fn returned_values(function: &Function, types: &TypeRegistry) -> Vec<Type> {
    type_parts(&function.return_type, types)
        .into_iter()
        .filter_map(|part| match part {
            Part::Value(ty) => Some(ty),
            _ => None,
        })
        .collect()
}

fn count(n: usize, what: &str) -> String {
    format!("{} {}{}", n, what, if n == 1 { "" } else { "s" })
}

fn describe_parts(parts: &[Part]) -> String {
    let qubits = parts.iter().filter(|p| **p == Part::Qubit).count();
    match (qubits, parts.len() - qubits) {
        (qubits, 0) => count(qubits, "qubit"),
        (0, bits) => count(bits, "bit"),
        // The order matters for the digits.
        _ => {
            let names = parts.iter().map(|p| match p {
                Part::Qubit => "qubit",
                _ => "bit",
            });
            format!("({})", names.collect::<Vec<_>>().join(", "))
        }
    }
}

fn describe_input(parts: &[Part], values: &[Type]) -> String {
    let mut text = describe_parts(parts);
    for value in values {
        text += match value {
            Type::Int => ", an int",
            Type::Float => ", a float",
            Type::Bool => ", a bool",
            _ => ", a string",
        };
    }
    text
}

fn label(digits: &[u8]) -> String {
    digits.iter().map(|d| char::from(b'0' + d)).collect()
}

fn check_labels(labels: &[&Vec<u8>], outputs: &[Part], function: &Function) -> Form<()> {
    for (i, digits) in labels.iter().enumerate() {
        if digits.len() != outputs.len() {
            return wrong(
                format!(
                    "'{}' has {}, but the result of '{}' has {}",
                    label(digits),
                    count(digits.len(), "digit"),
                    function.name,
                    describe_parts(outputs)
                ),
                if function.has_inout() {
                    "Use one digit for each: first the `inout` parameters, then the returned value"
                } else {
                    "Use one digit for each, from left to right"
                },
            );
        }
        if labels[..i].contains(digits) {
            return wrong(
                format!("'{}' is listed twice", label(digits)),
                "List each result once",
            );
        }
    }
    Ok(())
}

fn check_total(list: &[Percentage]) -> Form<()> {
    let total: f64 = list.iter().map(|p| p.percent.value).sum();
    let rounding: f64 = list.iter().map(|p| p.percent.rounding()).sum();
    if (total - 100.0).abs() <= rounding + 1e-7 {
        return Ok(());
    }
    wrong(
        format!("The percentages add up to {}%, not 100%", number(total)),
        "List every result that can occur; results that are not listed must never occur",
    )
}

/// An expected state.
struct Target {
    /// One amplitude per label, with length 1.
    state: Vec<Amplitude>,
    /// How far off the actual state may be, because of the rounding of the written numbers.
    tolerance: f64,
}

impl Target {
    fn new(terms: &[Term]) -> Form<Self> {
        let parts = || terms.iter().flat_map(|t| [t.re, t.im]);
        let square = |sum: f64, x: f64| sum + x * x;
        let length = parts().map(|d| d.value).fold(0.0, square).sqrt();
        if length == 0.0 {
            return wrong("All amplitudes of the state are 0", "Example: |00> + |11>");
        }
        let mut tolerance = TOLERANCE;
        // Whole numbers only say how the terms compare: `3|0> + 4|1>`.
        if parts().any(|d: Decimal| d.places > 0) && (length - 1.0).abs() > TOLERANCE {
            let rounding = parts().map(|d| d.rounding()).fold(0.0, square).sqrt();
            if (length - 1.0).abs() > rounding + TOLERANCE {
                return wrong(
                    format!(
                        "The squares of the amplitudes add up to {}, not 1",
                        number(length * length)
                    ),
                    "An amplitude is the square root of a probability. Use whole numbers to compare the terms (`|00> + |11>`), or percentages (`00: 50%, 11: 50%`)",
                );
            }
            tolerance += rounding / length;
        }
        let size = terms.first().map_or(0, |t| t.digits.len());
        if size > MAX_QUBITS {
            // Never used: the simulation refuses to run, and the user is told about it.
            let state = Vec::new();
            return Ok(Self { state, tolerance });
        }
        let mut state = vec![Amplitude::ZERO; 1 << size];
        for term in terms {
            let index = term.digits.iter().fold(0, |i, d| i << 1 | *d as usize);
            state[index] = Amplitude {
                re: term.re.value / length,
                im: term.im.value / length,
            };
        }
        Ok(Self { state, tolerance })
    }
}

// ------------------------------------------------------------------------ check

/// Why a promise is not kept.
enum Problem {
    Broken(Difference),
    /// The question makes no sense for this function: why, and what to do.
    Refused(String, &'static str),
    /// The function does not compile.
    Invalid(Vec<Diagnostic>),
    /// Too large, or too hard to follow: why, and what to do.
    Unchecked(String, String),
}

#[derive(Default)]
struct Difference {
    given: Option<String>,
    expected: String,
    actual: String,
    /// The measurement results for which the promise fails, if it does not always fail.
    when: Option<String>,
    hint: Option<String>,
}

/// Check every promise of a program that passed all earlier phases.
///
/// Every promise adds to `reports`, and one that is too large to check also to `warnings`.
/// Functions that are not `wanted` are left out, because their promises have been checked before.
pub fn check_program(
    program: &Program,
    types: &TypeRegistry,
    wanted: impl Fn(&Function) -> bool,
    warnings: &mut Vec<Diagnostic>,
    reports: &mut Vec<PromiseReport>,
) -> Result<(), Vec<Diagnostic>> {
    let mut errors = Vec::new();
    for function in program.functions.iter().filter(|f| wanted(f)) {
        for promise in &function.promises {
            let (span, name) = (&promise.span, &function.name);
            let status = match (Check { program, types }).promise(function, promise) {
                Ok(()) => PromiseStatus::Kept,
                Err(Problem::Unchecked(reason, hint)) => {
                    let message = format!("the promise of '{}' was not checked: {}", name, reason);
                    warnings.push(Diagnostic::warning(Phase::Promise, span, message, hint));
                    PromiseStatus::Unchecked
                }
                Err(Problem::Broken(difference)) => {
                    let message = format!("'{}' does not do what it promises", name);
                    let mut error = Diagnostic::error(Phase::Promise, span, message, "");
                    error.hint = Some(difference.hint());
                    error.notes = difference.notes();
                    errors.push(error);
                    PromiseStatus::Broken
                }
                Err(Problem::Refused(reason, hint)) => {
                    errors.push(Diagnostic::error(Phase::Promise, span, reason, hint));
                    PromiseStatus::Invalid
                }
                Err(Problem::Invalid(list)) => {
                    errors.extend(list.into_iter().map(|e| {
                        let same_file = e.span.as_ref().is_none_or(|s| s.file == span.file);
                        let place = format!("{}:{}", span.line, span.column);
                        let of = if same_file { "" } else { " of another file" };
                        let detail = format!(
                            "\n  while checking the promise of '{name}' at line {place}{of}"
                        );
                        e.relate(span, "found while checking this promise", detail)
                    }));
                    PromiseStatus::Invalid
                }
            };
            reports.push(PromiseReport {
                function: name.clone(),
                span: span.clone(),
                status,
            });
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

impl Difference {
    fn notes(&self) -> Vec<(&'static str, String)> {
        let mut notes = Vec::new();
        notes.extend(self.given.clone().map(|given| ("given", given)));
        notes.push(("expected", self.expected.clone()));
        notes.push(("actual", self.actual.clone()));
        notes.extend(self.when.clone().map(|when| ("when", when)));
        notes
    }

    fn hint(&self) -> String {
        self.hint.clone().unwrap_or_else(|| {
            "Look for a missing, extra or swapped gate in the function, or correct the promise"
                .to_string()
        })
    }
}

fn internal(message: impl Into<String>) -> Problem {
    Problem::Invalid(vec![Diagnostic::internal("Simulation error", message)])
}

fn too_large(message: impl Into<String>) -> Problem {
    let hint = "Give the function a smaller size, such as a shorter register, or split it up";
    Problem::Unchecked(message.into(), hint.to_string())
}

/// A function that has been run on the input of a promise.
struct Run<'a> {
    name: &'a str,
    trial: Trial,
    branches: Vec<Branch>,
}

struct Check<'a> {
    program: &'a Program,
    types: &'a TypeRegistry,
}

impl Check<'_> {
    fn promise(&self, function: &Function, promise: &Promise) -> Result<(), Problem> {
        let inputs = input_parts(function, self.types);
        let digits: Option<&[u8]> = match &promise.given {
            Some(Given::Digits(digits)) => Some(digits),
            _ if inputs.is_empty() => Some(&[]),
            _ => None,
        };
        let run = self.run(function, function, promise, digits, true)?;
        run.has_result()?;
        let given = |difference: Difference| {
            // An example takes the place of `any`.
            let input = difference.given.clone().or(match digits {
                Some([]) => None,
                Some(digits) => Some(label(digits)),
                None => Some("any".to_string()),
            });
            let all: Vec<String> = input
                .into_iter()
                .chain(run.trial.settings.iter().cloned())
                .collect();
            Problem::Broken(Difference {
                given: (!all.is_empty()).then(|| all.join(", ")),
                ..difference
            })
        };

        match &promise.expect {
            Expect::Percent(list) => run.percentages(list, given),
            Expect::State(terms) => {
                let target = Target::new(terms).map_err(|(message, _)| internal(message))?;
                let expected = Behaviour::constant(&target.state);
                if promise.exactly {
                    let actual = run.exact_behaviour()?;
                    let difference = actual.compare(&expected, true, target.tolerance, &inputs)?;
                    return difference.map_or(Ok(()), |d| Err(given(d)));
                }
                let Err(difference) = run.state(&target) else {
                    return Ok(());
                };
                if digits.is_none() {
                    // Name an input for which it fails.
                    let actual = Behaviour::new(&run)?;
                    let expected = expected.for_all_inputs_of(&actual);
                    if let Ok(Some(example)) =
                        actual.compare(&expected, false, target.tolerance, &inputs)
                    {
                        return Err(given(Difference {
                            expected: difference.expected,
                            ..example
                        }));
                    }
                }
                Err(given(difference))
            }
            Expect::SameAs(..) | Expect::SameAsInput => {
                let other = match &promise.expect {
                    Expect::SameAs(other, _) => {
                        self.program.functions.iter().find(|f| f.name == *other)
                    }
                    _ => None,
                };
                let expected = match other {
                    Some(other) => self.run(other, function, promise, digits, true)?,
                    None => self.run(function, function, promise, digits, false)?,
                };
                expected.has_result()?;
                run.same_values(&expected, other.is_some())
                    .map_err(|p| match p {
                        Problem::Broken(difference) => given(difference),
                        other => other,
                    })?;
                let (actual, expected) = if promise.exactly {
                    (run.exact_behaviour()?, expected.exact_behaviour()?)
                } else {
                    (Behaviour::new(&run)?, Behaviour::new(&expected)?)
                };
                actual
                    .compare(&expected, promise.exactly, TOLERANCE, &inputs)?
                    .map_or(Ok(()), |difference| Err(given(difference)))
            }
        }
    }

    /// Run `function` on the input of a promise that belongs to `owner`.
    fn run<'a>(
        &self,
        function: &'a Function,
        owner: &Function,
        promise: &Promise,
        digits: Option<&[u8]>,
        body: bool,
    ) -> Result<Run<'a>, Problem> {
        // Another function can have other names for the same parameters.
        let settings = owner
            .params
            .iter()
            .filter(|p| is_setting(&p.ty, self.types));
        let values: Vec<&Expr> = settings
            .filter_map(|p| promise.values.iter().find(|(name, _, _)| *name == p.name))
            .map(|(_, value, _)| value)
            .collect();
        let input = TrialInput { digits, values };
        let trial = QirBuilder::new()
            .build_trial(self.program, function, &input, body)
            .map_err(|e| match e {
                TrialError::Invalid(errors) => Problem::Invalid(errors),
                TrialError::Unsupported(reason) => {
                    Problem::Unchecked(reason, "Return the same bit on every path".to_string())
                }
            })?;
        let mut verifier = QirAnalyzer::new();
        if !verifier.analyze_module(&trial.module) {
            return Err(Problem::Invalid(verifier.get_errors().to_vec()));
        }
        let branches = simulate(&trial.module).map_err(|e| {
            if !e.too_large {
                internal(e.to_string())
            } else if digits.is_none() {
                Problem::Unchecked(
                    e.message,
                    format!(
                        "Every input at once needs twice as many qubits; a single input such as `given {}` may still fit",
                        "0".repeat(trial.inputs.len())
                    ),
                )
            } else {
                too_large(e.message)
            }
        })?;
        Ok(Run {
            name: &function.name,
            trial,
            branches,
        })
    }
}

impl Run<'_> {
    fn block(&self) -> &QirBlock {
        let func = &self.trial.module.functions[0];
        &func.blocks[&func.entry_block]
    }

    /// Without a returned qubit or bit, the parameters are the result. They must still exist.
    fn has_result(&self) -> Result<(), Problem> {
        let func = &self.trial.module.functions[0];
        for wire in &self.trial.outputs {
            for op in self.block().all_ops() {
                if let (Wire::Qubit(q), QirOp::Measure { qubit, .. }) = (wire, op) {
                    if qubit.0 == *q {
                        let name = func.qubit_names.get(qubit);
                        return Err(Problem::Refused(
                            format!(
                                "'{}' measures '{}' and does not return the result, so there is nothing to check",
                                self.name,
                                name.cloned().unwrap_or_else(|| qubit.to_string())
                            ),
                            "Return the measurement result: `-> cbit`",
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    fn percentages(
        &self,
        list: &[Percentage],
        broken: impl Fn(Difference) -> Problem,
    ) -> Result<(), Problem> {
        let size = self.trial.outputs.len();
        // Fails if there are more bits than fit into a table.
        let actual = probabilities(&self.branches, &self.trial.outputs).map_err(too_large)?;
        let mut expected = BTreeMap::new();
        for p in list {
            let index = p.digits.iter().fold(0, |i, d| i << 1 | *d as usize);
            let (value, rounding) = (p.percent.value / 100.0, p.percent.rounding() / 100.0);
            expected.insert(index, (value, rounding));
        }
        let fits = actual.iter().enumerate().all(|(i, p)| {
            let (value, rounding) = expected.get(&i).copied().unwrap_or_default();
            (p - value).abs() <= rounding + TOLERANCE
        });
        if fits {
            return Ok(());
        }
        let listed: Vec<(usize, f64)> = expected
            .iter()
            .map(|(i, (value, _))| (*i, *value))
            .collect();
        let far = |by: &dyn Fn(usize) -> f64| {
            let mut listed = listed.iter();
            listed.any(|(i, value)| (actual[*i] - value).abs() > by(*i))
        };
        let hint = if !far(&|i| expected[&i].1 + TOLERANCE) {
            Some("Every result that can occur has to be listed, however rare it is")
        } else if !far(&|_| 0.01) {
            Some("Whole percentages are exact. With decimals, `33.3%` stands for anything that rounds to it")
        } else {
            None
        };
        let wanted = list.iter().map(|p| {
            let digits = format!("{:.*}", p.percent.places, p.percent.value);
            format!("{}: {}%", label(&p.digits), digits)
        });
        let found = actual.iter().enumerate().filter(|(_, p)| **p > TOLERANCE);
        let found = found.map(|(i, p)| format!("{:0size$b}: {}%", i, number(p * 100.0)));
        Err(broken(Difference {
            expected: first_few(wanted),
            actual: first_few(found),
            hint: hint.map(str::to_string),
            ..Difference::default()
        }))
    }

    /// Whether the result is in the state `target` for every measurement result.
    fn state(&self, target: &Target) -> Result<(), Difference> {
        let outputs = qubits(&self.trial.outputs);
        let fails = |branch: &&Branch| match branch.distance(&outputs, &target.state) {
            Ok(distance) => distance > target.tolerance,
            Err(_) => true,
        };
        let failed: Vec<&Branch> = self.branches.iter().filter(fails).collect();
        // `max_by` returns the last of several equal ones.
        let Some(worst) = failed
            .iter()
            .rev()
            .max_by(|a, b| a.probability.total_cmp(&b.probability))
        else {
            return Ok(());
        };
        let mut outcome = Outcome::new();
        outcome.insert(Vec::new(), worst.parts(&outputs).unwrap_or_default());
        let expected = Outcome::from([(Vec::new(), vec![target.state.clone()])]);
        let (expected, actual, hint) = describe(&expected, &outcome, false);

        let inputs = self.trial.inputs.iter().chain(&self.trial.references);
        let inputs: Vec<usize> = inputs.filter_map(bit).collect();
        let bits = |branch: &Branch| -> String {
            (0..branch.bits.len())
                .filter(|b| !inputs.contains(b))
                .map(|b| if branch.bits[b] { '1' } else { '0' })
                .collect()
        };
        let when = (failed.len() < self.branches.len()).then(|| {
            // `actual` belongs to the first one.
            let others = failed.iter().filter(|b| !std::ptr::eq(**b, *worst));
            let mut results = vec![bits(worst)];
            results.extend(others.take(3).map(|b| bits(b)));
            if failed.len() > results.len() {
                results.push(format!("{} other results", failed.len() - results.len()));
            }
            let total: f64 = failed.iter().map(|b| b.probability).sum();
            format!(
                "the measurements give {} ({}% of the time)",
                results.join(" or "),
                number(total * 100.0)
            )
        });
        Err(Difference {
            expected,
            actual,
            when,
            hint,
            ..Difference::default()
        })
    }

    /// Compare returned numbers, bools and strings.
    fn same_values(&self, other: &Run, is_function: bool) -> Result<(), Problem> {
        if !is_function {
            return Ok(());
        }
        for (mine, theirs) in self.trial.values.iter().zip(&other.trial.values) {
            let (Some(mine), Some(theirs)) = (mine, theirs) else {
                let reason = format!(
                    "'{}' or '{}' also returns a number or bool that depends on a measurement",
                    self.name, other.name
                );
                return Err(Problem::Unchecked(
                    reason,
                    "Return the cbit instead".to_string(),
                ));
            };
            if mine != theirs {
                return Err(Problem::Broken(Difference {
                    expected: format!("{} as the returned value", theirs),
                    actual: mine.clone(),
                    ..Difference::default()
                }));
            }
        }
        Ok(())
    }

    /// The behaviour with its global phase, which only a function that can be undone has.
    fn exact_behaviour(&self) -> Result<Behaviour, Problem> {
        let hint = "Leave out `exactly` if the function is never used inside a controlled gate";
        let measures = |op: &QirOp| matches!(op, QirOp::Measure { .. } | QirOp::If { .. });
        if self.block().ops.iter().any(measures) {
            return Err(Problem::Refused(
                format!(
                    "'{}' measures a qubit, so it cannot be used inside a controlled gate",
                    self.name
                ),
                hint,
            ));
        }
        let outputs = &self.trial.outputs;
        if self.trial.inputs.iter().any(|wire| !outputs.contains(wire)) {
            return Err(Problem::Refused(
                format!(
                    "'{}' does not return all qubits that it takes, so it cannot be used inside a controlled gate",
                    self.name
                ),
                hint,
            ));
        }

        // Helper qubits must be back in the state that they started in.
        let mut all = qubits(&self.trial.references);
        all.extend(qubits(outputs));
        let known = all.len();
        let mut start = 0;
        for op in &self.block().ops {
            if let QirOp::AllocQubit { qubit, init_state } = op {
                if !all[..known].contains(&qubit.0) {
                    all.push(qubit.0);
                    start = start << 1 | (*init_state == Some(BitState::One)) as usize;
                }
            }
        }
        let helpers = 1usize << (all.len() - known);
        let state = self.branches[0].parts(&all).map_err(internal)?.remove(0);
        let changed: f64 = state
            .iter()
            .enumerate()
            .filter(|(i, _)| i % helpers != start)
            .map(|(_, a)| a.norm_sqr())
            .sum();
        if changed.sqrt() > TOLERANCE {
            return Err(Problem::Refused(
                format!(
                    "'{}' does not bring its helper qubits back to where they started, so it cannot be used inside a controlled gate",
                    self.name
                ),
                hint,
            ));
        }
        let mut behaviour = Behaviour::shape(self);
        let kept = state.into_iter().skip(start).step_by(helpers).collect();
        behaviour.groups.insert(Default::default(), vec![kept]);
        Ok(behaviour)
    }
}

fn qubits(wires: &[Wire]) -> Vec<usize> {
    wires
        .iter()
        .filter_map(|wire| match wire {
            Wire::Qubit(q) => Some(*q),
            Wire::Bit(_) => None,
        })
        .collect()
}

fn bit(wire: &Wire) -> Option<usize> {
    match wire {
        Wire::Bit(b) => Some(*b),
        Wire::Qubit(_) => None,
    }
}

// ------------------------------------------------------------------- comparison

/// What comes out for one input: for each value of the returned bits, the states of the returned
/// qubits. All squares together add up to 1. Several states for the same bits are a random mix.
type Outcome = BTreeMap<Bits, Vec<State>>;

type Bits = Vec<bool>;
type State = Vec<Amplitude>;

/// What a function does to each input.
struct Behaviour {
    /// Input qubits and bits that are not fixed.
    free_qubits: usize,
    free_bits: usize,
    /// Amplitudes of the returned qubits.
    size: usize,
    /// By the bits that go in and the bits that come out. In each state, the free input qubits are
    /// the leftmost digits.
    groups: BTreeMap<(Bits, Bits), Vec<State>>,
}

/// An input for which two functions differ.
struct Probe {
    bits: Vec<bool>,
    terms: Vec<(usize, Amplitude)>,
}

impl Behaviour {
    fn shape(run: &Run) -> Self {
        let free_qubits = qubits(&run.trial.references).len();
        Self {
            free_qubits,
            free_bits: run.trial.references.len() - free_qubits,
            size: 1 << qubits(&run.trial.outputs).len(),
            groups: BTreeMap::new(),
        }
    }

    fn new(run: &Run) -> Result<Self, Problem> {
        let mut behaviour = Self::shape(run);
        let mut wires = qubits(&run.trial.references);
        wires.extend(qubits(&run.trial.outputs));
        for branch in &run.branches {
            let read = |wires: &[Wire]| -> Vec<bool> {
                wires
                    .iter()
                    .filter_map(bit)
                    .map(|b| branch.bits[b])
                    .collect()
            };
            let key = (read(&run.trial.references), read(&run.trial.outputs));
            let parts = branch.parts(&wires).map_err(internal)?;
            behaviour.groups.entry(key).or_default().extend(parts);
        }
        Ok(behaviour)
    }

    /// A function without inputs that makes `state`.
    fn constant(state: &[Amplitude]) -> Self {
        Self {
            free_qubits: 0,
            free_bits: 0,
            size: state.len(),
            groups: BTreeMap::from([(Default::default(), vec![state.to_vec()])]),
        }
    }

    /// The same result, but with the inputs of `other`. They are thrown away.
    fn for_all_inputs_of(&self, other: &Self) -> Self {
        let state = &self.groups.values().next().expect("one state")[0];
        let inputs = 1usize << other.free_qubits;
        let scale = 1.0 / ((inputs << other.free_bits) as f64).sqrt();
        let mut groups = BTreeMap::new();
        for (bits, _) in other.groups.keys() {
            groups.entry((bits.clone(), Vec::new())).or_insert_with(|| {
                (0..inputs)
                    .map(|input| {
                        let mut part = vec![Amplitude::ZERO; inputs * state.len()];
                        for (i, a) in state.iter().enumerate() {
                            part[input * state.len() + i] = a.scale(scale);
                        }
                        part
                    })
                    .collect::<Vec<_>>()
            });
        }
        Self {
            groups,
            free_qubits: other.free_qubits,
            free_bits: other.free_bits,
            size: other.size,
        }
    }

    /// `None` if both do the same.
    fn compare(
        &self,
        expected: &Self,
        exactly: bool,
        tolerance: f64,
        inputs: &[Part],
    ) -> Result<Option<Difference>, Problem> {
        let mut steps = 0;
        if distance(&self.groups, &expected.groups, exactly, &mut steps)? <= tolerance {
            return Ok(None);
        }

        let Some(probe) = self.example(expected, exactly, tolerance) else {
            // The difference is certain. Without an example, there is only less to show.
            return Ok(Some(Difference {
                given: Some("some superposition or entangled input".to_string()),
                expected: "the same result".to_string(),
                actual: "a different one".to_string(),
                ..Difference::default()
            }));
        };
        let mut wanted = expected.outcome(&probe);
        if !exactly {
            for state in wanted.values_mut().flatten() {
                align(state, None);
            }
        }
        let (expected, actual, hint) = describe(&wanted, &self.outcome(&probe), exactly);
        Ok(Some(Difference {
            given: (self.free_qubits + self.free_bits > 0).then(|| probe.text(inputs)),
            expected,
            actual,
            hint,
            when: None,
        }))
    }

    /// An input for which the difference is easy to see.
    fn example(&self, expected: &Self, exactly: bool, tolerance: f64) -> Option<Probe> {
        let states = 1usize << self.free_qubits;
        let bits = || {
            (0..1usize << self.free_bits).map(|i| -> Vec<bool> {
                (0..self.free_bits).rev().map(|b| i >> b & 1 == 1).collect()
            })
        };
        let basis = bits().flat_map(|bits| {
            (0..states).map(move |x| Probe {
                bits: bits.clone(),
                terms: vec![(x, Amplitude::ONE)],
            })
        });
        // Each basis state may be right, but not the phase between two of them.
        let phases = [Amplitude::ONE, Amplitude { re: 0.0, im: 1.0 }];
        let pairs = bits().flat_map(|bits| {
            (0..states).flat_map(move |x| {
                let bits = bits.clone();
                (x + 1..states).flat_map(move |y| {
                    let bits = bits.clone();
                    phases.map(|phase| Probe {
                        bits: bits.clone(),
                        terms: vec![(x, Amplitude::ONE), (y, phase)],
                    })
                })
            })
        });
        let parts: usize = [self, expected]
            .iter()
            .flat_map(|b| b.groups.values())
            .map(|states| states.len())
            .sum();
        // An example is not worth waiting for long.
        let mut steps = MAX_STEPS / 8 * 7;
        let mut find = |probes: &mut dyn Iterator<Item = Probe>| -> Option<Probe> {
            let mut best: Option<(f64, Probe)> = None;
            for probe in probes {
                steps = steps.saturating_add(parts * self.size);
                let (mine, theirs) = (self.outcome(&probe), expected.outcome(&probe));
                let Ok(far) = distance(&mine, &theirs, exactly, &mut steps) else {
                    break;
                };
                if far > tolerance && best.as_ref().is_none_or(|(most, _)| far > *most) {
                    best = Some((far, probe));
                }
                if far > 0.1 || steps > MAX_STEPS {
                    break;
                }
            }
            best.map(|(_, probe)| probe)
        };
        find(&mut { basis }).or_else(|| find(&mut { pairs }))
    }

    /// What comes out for one input. `probe` needs not have length 1.
    fn outcome(&self, probe: &Probe) -> Outcome {
        let length: f64 = probe.terms.iter().map(|(_, a)| a.norm_sqr()).sum();
        let inputs = (1usize << self.free_qubits << self.free_bits) as f64;
        let scale = (inputs / length).sqrt();
        let mut outcome = Outcome::new();
        for ((bits, out), parts) in &self.groups {
            if *bits != probe.bits {
                continue;
            }
            for part in parts {
                let mut state = vec![Amplitude::ZERO; self.size];
                for (x, a) in &probe.terms {
                    let output = &part[x * self.size..(x + 1) * self.size];
                    for (sum, value) in state.iter_mut().zip(output) {
                        *sum = sum.add(a.scale(scale).mul(*value));
                    }
                }
                if norm(&state) > TOLERANCE / 1000.0 {
                    outcome.entry(out.clone()).or_default().push(state);
                }
            }
        }
        outcome
    }
}

impl Probe {
    fn text(&self, inputs: &[Part]) -> String {
        let mut qubits = inputs.iter().filter(|p| **p == Part::Qubit).count();
        let (first, _) = self.terms[0];
        if let Some((second, a)) = self.terms.get(1) {
            let phase = if a.im == 0.0 { "" } else { "i" };
            let text = format!("|{:0qubits$b}> + {}|{:0qubits$b}>", first, phase, second);
            return with_bits(text, &self.bits);
        }
        // One digit for each input, as in `given`.
        let mut bits = self.bits.iter();
        let digits = inputs.iter().map(|part| {
            let one = if *part == Part::Bit {
                bits.next() == Some(&true)
            } else {
                qubits -= 1;
                first >> qubits & 1 == 1
            };
            if one {
                '1'
            } else {
                '0'
            }
        });
        digits.collect()
    }
}

fn norm(state: &[Amplitude]) -> f64 {
    state.iter().map(|a| a.norm_sqr()).sum::<f64>().sqrt()
}

/// `<a|b>`
fn overlap(a: &[Amplitude], b: &[Amplitude]) -> Amplitude {
    a.iter()
        .zip(b)
        .fold(Amplitude::ZERO, |sum, (a, b)| sum.add(a.conj().mul(*b)))
}

/// `a - factor * b`
fn subtract(a: &mut [Amplitude], factor: Amplitude, b: &[Amplitude]) {
    let factor = factor.scale(-1.0);
    for (a, b) in a.iter_mut().zip(b) {
        *a = a.add(factor.mul(*b));
    }
}

/// How different two sets of states are, over all keys. 0 means that nothing can tell them apart.
fn distance<K: Ord>(
    a: &BTreeMap<K, Vec<Vec<Amplitude>>>,
    b: &BTreeMap<K, Vec<Vec<Amplitude>>>,
    exactly: bool,
    steps: &mut usize,
) -> Result<f64, Problem> {
    let mut sum = 0.0;
    let only_b = b.iter().filter(|(key, _)| !a.contains_key(key));
    for key in a.keys().chain(only_b.map(|(key, _)| key)) {
        let empty = Vec::new();
        let (a, b) = (a.get(key).unwrap_or(&empty), b.get(key).unwrap_or(&empty));
        let d = if let ([a], [b], true) = (a.as_slice(), b.as_slice(), exactly) {
            let mut rest = a.clone();
            subtract(&mut rest, Amplitude::ONE, b);
            norm(&rest)
        } else {
            mix_distance(a, b, steps)?
        };
        sum += d * d;
    }
    Ok(sum.sqrt())
}

/// The distance between the density matrices of two random mixes of states.
///
/// The matrices are far too large to write down. But they are 0 outside of the space that the states
/// span, and this space has few dimensions, so it is enough to compare them there.
fn mix_distance(
    a: &[Vec<Amplitude>],
    b: &[Vec<Amplitude>],
    steps: &mut usize,
) -> Result<f64, Problem> {
    // An orthogonal basis, and each state as a combination of it.
    let mut basis: Vec<Vec<Amplitude>> = Vec::new();
    let mut combinations: Vec<Vec<Amplitude>> = Vec::new();
    for state in a.iter().chain(b) {
        let mut rest = state.clone();
        let mut combination = vec![Amplitude::ZERO; basis.len()];
        *steps = steps.saturating_add(4 * (basis.len() + 1) * state.len());
        if *steps > MAX_STEPS {
            return Err(too_large(
                "too large to compare: the results have too many different states",
            ));
        }
        // The second round removes the rounding errors of the first.
        for _ in 0..2 {
            for (part, direction) in combination.iter_mut().zip(&basis) {
                let along = overlap(direction, &rest);
                subtract(&mut rest, along, direction);
                *part = part.add(along);
            }
        }
        let new = norm(&rest);
        if new > TOLERANCE / 1000.0 {
            basis.push(rest.iter().map(|x| x.scale(1.0 / new)).collect());
            combination.push(Amplitude { re: new, im: 0.0 });
        }
        combinations.push(combination);
    }

    let n = basis.len();
    let mut difference = vec![Amplitude::ZERO; n * n];
    for (k, c) in combinations.iter().enumerate() {
        let sign = if k < a.len() { 1.0 } else { -1.0 };
        for (i, x) in c.iter().enumerate() {
            for (j, y) in c.iter().enumerate() {
                let cell = &mut difference[i * n + j];
                *cell = cell.add(x.mul(y.conj()).scale(sign));
            }
        }
    }
    Ok(norm(&difference))
}

// ------------------------------------------------------------------------- text

/// A number with as many decimals as it takes: `50`, `0.6`, `33.3333`, `0.00002`.
fn number(x: f64) -> String {
    let short = |places: usize| {
        let text = format!("{:.*}", places, x);
        let text = match text.contains('.') {
            true => text.trim_end_matches('0').trim_end_matches('.'),
            false => &text,
        };
        if text == "-0" { "0" } else { text }.to_string()
    };
    let exact = (0..=2)
        .map(short)
        .find(|text| text.parse().is_ok_and(|y: f64| (y - x).abs() < 1e-9));
    exact.unwrap_or_else(|| {
        // 0.70000001 must not look like 0.7.
        let decimals = |places| short(places).split_once('.').map_or(0, |(_, d)| d.len());
        let places = (4..12).find(|places| decimals(*places) > 2).unwrap_or(12);
        format!("{:.*}", places, x)
    })
}

fn first_few(results: impl Iterator<Item = String>) -> String {
    let mut list: Vec<String> = results.collect();
    if list.len() > 9 {
        let more = list.len() - 8;
        list.truncate(8);
        list.push(format!("and {} more", more));
    }
    list.join(", ")
}

/// A state as it would be written in a promise.
fn state_text(state: &[Amplitude]) -> String {
    let digits = state.len().trailing_zeros() as usize;
    let largest = state
        .iter()
        .map(|a| a.norm_sqr())
        .fold(0.0, f64::max)
        .sqrt();
    let terms: Vec<(usize, Amplitude)> = state
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, a)| a.norm_sqr().sqrt() > TOLERANCE)
        .collect();
    let unit = |a: Amplitude| {
        let (re, im) = ((a.re / largest).abs(), (a.im / largest).abs());
        let near = |x: f64, y: f64| (x - y).abs() < TOLERANCE;
        near(re, 1.0) && near(im, 0.0) || near(re, 0.0) && near(im, 1.0)
    };
    let simple = terms.iter().all(|(_, a)| unit(*a));

    let mut text = String::new();
    for (index, a) in terms.iter().take(8) {
        let small = |x: f64| x.abs() < TOLERANCE;
        let (negative, factor) = if simple {
            let factor = if small(a.re) { "i" } else { "" };
            (a.re + a.im < 0.0, factor.to_string())
        } else if small(a.im) {
            (a.re < 0.0, number(a.re.abs()))
        } else if small(a.re) {
            (a.im < 0.0, number(a.im.abs()) + "i")
        } else {
            let sign = if a.im < 0.0 { "-" } else { "+" };
            let im = number(a.im.abs());
            (false, format!("({} {} {}i)", number(a.re), sign, im))
        };
        text += match (text.is_empty(), negative) {
            (true, true) => "-",
            (true, false) => "",
            (false, true) => " - ",
            (false, false) => " + ",
        };
        text += &format!("{}|{:0digits$b}>", factor, index);
    }
    if terms.len() > 8 {
        text += &format!(" and {} more terms", terms.len() - 8);
    }
    text
}

/// One of the states in an outcome.
struct Case {
    bits: Bits,
    probability: f64,
    state: State,
}

/// The different states in an outcome. `None` if there are many.
fn cases(outcome: &Outcome) -> Option<Vec<Case>> {
    let mut list: Vec<Case> = Vec::new();
    for (bits, states) in outcome {
        for state in states {
            let length = norm(state);
            let probability = length * length;
            let same = |case: &Case| {
                let shared = overlap(&case.state, state).norm_sqr() / probability;
                case.bits == *bits && 1.0 - shared < TOLERANCE
            };
            match list.iter().position(same) {
                Some(i) => list[i].probability += probability,
                None if list.len() == 4 => return None,
                None => list.push(Case {
                    bits: bits.clone(),
                    probability,
                    state: state.iter().map(|a| a.scale(1.0 / length)).collect(),
                }),
            }
        }
    }
    Some(list)
}

/// Turn `state` so that it can be compared with `like` by eye.
fn align(state: &mut [Amplitude], like: Option<&State>) {
    let large = |a: &Amplitude| a.norm_sqr().sqrt() > 1e-6;
    let shared = like.and_then(|like| {
        let both = state.iter().zip(like);
        let (a, b) = both.clone().find(|(a, b)| large(a) && large(b))?;
        Some(b.mul(a.conj()))
    });
    let first = || state.iter().find(|a| large(a)).map(|a| a.conj());
    if let Some(turn) = shared.or_else(first) {
        let turn = turn.scale(1.0 / turn.norm_sqr().sqrt());
        for a in state {
            *a = a.mul(turn);
        }
    }
}

/// The probability of each result, by returned bits and then by returned qubits.
fn chances(outcome: &Outcome) -> BTreeMap<(Bits, usize), f64> {
    let mut all = BTreeMap::new();
    for (bits, states) in outcome {
        for (i, a) in states.iter().flat_map(|s| s.iter().enumerate()) {
            *all.entry((bits.clone(), i)).or_insert(0.0) += a.norm_sqr();
        }
    }
    all.retain(|_, p| *p > TOLERANCE);
    all
}

/// Two outcomes side by side, and a hint about what differs.
fn describe(
    expected: &Outcome,
    actual: &Outcome,
    exactly: bool,
) -> (String, String, Option<String>) {
    let (a, b) = (chances(expected), chances(actual));
    let same_chances = a.len() == b.len()
        && a.iter()
            .all(|(key, p)| b.get(key).is_some_and(|q| (p - q).abs() < TOLERANCE));
    let single = |outcome: &Outcome| outcome.values().flatten().all(|state| state.len() == 1);
    if single(expected) && single(actual) {
        // Only bits.
        let text = |all: &BTreeMap<(Bits, usize), f64>| {
            let list = all
                .iter()
                .map(|((bits, _), p)| format!("{}: {}%", bit_text(bits), number(p * 100.0)));
            list.collect::<Vec<_>>().join(", ")
        };
        return (text(&a), text(&b), None);
    }

    let (theirs, ours) = (cases(expected), cases(actual));
    let reference = theirs.as_ref().map(|list| list[0].state.clone());
    let text = |list: Option<Vec<Case>>, turn: bool| {
        let Some(mut list) = list else {
            return "a random mix of many states".to_string();
        };
        let alone = list.len() == 1;
        let texts = list.iter_mut().map(|case| {
            if turn {
                align(&mut case.state, reference.as_ref());
            }
            let mut text = with_bits(state_text(&case.state), &case.bits);
            if !alone {
                text = format!("{} ({}%)", text, number(case.probability * 100.0));
            }
            text
        });
        texts.collect::<Vec<_>>().join(" or ")
    };
    let count = |list: &Option<Vec<Case>>| list.as_ref().map_or(usize::MAX, |l| l.len());
    let hint = if !same_chances {
        None
    } else if count(&ours) < count(&theirs) {
        Some("The percentages are right, but a random mix of states was expected, as after a measurement")
    } else if count(&ours) > count(&theirs) {
        Some("The percentages are right, but the qubits end in a random mix of states. Look for a missing correction after a measurement, or for a helper qubit that is still entangled with them")
    } else if exactly && matches!(distance(expected, actual, false, &mut 0), Ok(d) if d < TOLERANCE)
    {
        Some("Only the global phase is different. That matters if the function is used inside a controlled gate, or if other inputs get a different phase")
    } else {
        Some("The percentages are right, but not the phases between the terms")
    };
    (
        text(theirs, false),
        text(ours, !exactly),
        hint.map(str::to_string),
    )
}

fn with_bits(state: String, bits: &[bool]) -> String {
    match bits.len() {
        0 => state,
        1 => format!("{} with bit {}", state, bit_text(bits)),
        _ => format!("{} with bits {}", state, bit_text(bits)),
    }
}

fn bit_text(bits: &[bool]) -> String {
    bits.iter().map(|b| if *b { '1' } else { '0' }).collect()
}
