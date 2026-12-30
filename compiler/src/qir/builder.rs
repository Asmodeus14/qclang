// src/qir/builder.rs - lowers a checked AST to QCLang's internal IR
//
// The emitted OpenQASM 3 is a flat circuit, so the builder *evaluates* all
// classical computation at compile time while it walks `main`:
//
// * int/float/bool expressions are folded to constants;
// * `for`/`qfor` loops and `while` loops with compile-time conditions are
//   unrolled (with an iteration budget);
// * `if` with a compile-time condition lowers only the branch that is taken;
// * a call to a user function lowers the function's body in place, with its own
//   variables and freshly allocated qubits and classical bits.
//
// An `if` that tests a measured bit becomes an `If` operation. Both branches
// are lowered from the same starting state and then joined: a qubit consumed in
// either one is gone, and a classical value that differs is run-time data.
//
// Anything the target cannot represent faithfully is a hard error rather than
// a silently different circuit: quantum operations under any other run-time
// condition, `qif`, or operands that do not resolve to concrete qubits.
// Classical-only code that depends on measurement results (e.g. comparing two
// cbits to compute a return value) is accepted with a warning, because it has
// no effect on the emitted circuit.
use super::*;
use crate::ast::{
    BinaryOp, Expr, Function, Gate as AstGate, Param, Program, Span, Stmt, Type, UnaryOp,
};
use crate::diagnostic::{line_of, plural, Diagnostic, Phase};
use crate::semantics::analyzer::bounds_hint;
use crate::semantics::symbols::TypeRegistry;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub mod trial;

/// Upper bound on the total number of loop iterations unrolled per program.
pub const MAX_UNROLLED_ITERATIONS: usize = 100_000;

/// Upper bound on the total number of calls inlined per program.
pub const MAX_INLINED_CALLS: usize = 100_000;

/// Upper bound on calls inside calls, so that lowering cannot exhaust the stack.
pub const MAX_CALL_DEPTH: usize = 64;

/// Upper bound on the statements and expressions around a call, also those of its callers. The
/// parser limits a single function, but calls add up. The command line has a stack of 64 MB, while a
/// browser gives WebAssembly about 1 MB.
pub const MAX_CALL_NESTING: usize = if cfg!(target_arch = "wasm32") {
    1000
} else {
    3000
};

/// A compile-time value of a QCLang expression.
#[derive(Debug, Clone, PartialEq)]
enum Val {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Qubit(QubitId),
    /// Where a qubit used to be, and the line that moved it somewhere else.
    Moved(QubitId, SourceLoc),
    /// A classical bit slot. Its contents are only known at run time.
    Cbit(CbitId),
    Array(Vec<Val>),
    Tuple(Vec<Val>),
    Struct(Vec<(String, Val)>),
    /// A bool that is true when the classical bit holds this value.
    Test(CbitId, bool),
    /// A classical value that depends on run-time data (measurement results).
    Runtime,
}

type Scopes = Vec<HashMap<String, Val>>;

/// How control leaves a statement.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Flow {
    Normal,
    Break,
    Continue,
    Return,
    /// A measurement result decides whether the loop ends or goes on here.
    Undecided,
}

/// One branch of an `if` on a measurement result, after lowering.
struct Arm {
    block: QirBlock,
    flow: Flow,
    scopes: Scopes,
    divergence: Option<Divergence>,
}

/// A place that some measurement results do not get past.
#[derive(Debug, Clone, Copy)]
struct Divergence {
    what: Decider,
    at: SourceLoc,
}

/// What looks at the measurement result.
#[derive(Debug, Clone, Copy)]
enum Decider {
    /// An `if` with a `return` in one branch.
    If,
    /// A loop with a `return`.
    Loop,
    /// The left side of `&&`.
    And,
    /// The left side of `||`.
    Or,
}

/// Error marker; the message has already been pushed to `errors`.
struct Failed;

type Lower<T> = Result<T, Failed>;

pub struct QirBuilder {
    module: QirModule,
    scopes: Scopes,
    errors: Vec<Diagnostic>,
    warnings: Vec<Diagnostic>,
    iterations: usize,
    functions: HashMap<String, Rc<Function>>,
    types: TypeRegistry,
    /// The calls being inlined, outermost first: function name and call line.
    calls: Vec<(String, SourceLoc)>,
    inlined_calls: usize,
    /// How many statements and expressions are being lowered, each inside the one before.
    nesting: usize,
    /// The value returned so far by the function being lowered. If it depends
    /// on a measurement which qubit or bit that is, this is `Runtime`.
    returned: Option<Val>,
    /// How many `if`s on a measurement result surround this point.
    arm_depth: usize,
    /// The `arm_depth` at which each classical bit was allocated.
    cbit_depth: HashMap<CbitId, usize>,
    /// Classical bits that can hold a measurement result, and whether they do
    /// on every path.
    measured_cbits: HashMap<CbitId, bool>,
    /// Classical bits known under more than one name.
    shared_cbits: HashSet<CbitId>,
    /// `c[i] = f(q);` makes the bit allocated inside `f` the same as `c[i]`.
    merged_cbits: HashMap<CbitId, CbitId>,
    /// How many times a declaration or assignment has created qubits or classical bits.
    claims: usize,
    /// Set once control flow after this point depends on a run-time value
    /// (e.g. a `return` inside a measurement-dependent `if`). Quantum
    /// operations after that point cannot be emitted unconditionally.
    divergence: Option<Divergence>,
    /// Source location of the construct currently being lowered; attached to
    /// every emitted op so later diagnostics can point at the source.
    loc: SourceLoc,
}

impl Default for QirBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl QirBuilder {
    pub fn new() -> Self {
        Self {
            module: QirModule::new("main"),
            scopes: Vec::new(),
            errors: Vec::new(),
            warnings: Vec::new(),
            iterations: 0,
            functions: HashMap::new(),
            types: TypeRegistry::new(),
            calls: Vec::new(),
            inlined_calls: 0,
            nesting: 0,
            returned: None,
            arm_depth: 0,
            cbit_depth: HashMap::new(),
            measured_cbits: HashMap::new(),
            shared_cbits: HashSet::new(),
            merged_cbits: HashMap::new(),
            claims: 0,
            divergence: None,
            loc: SourceLoc::new(0, 0),
        }
    }

    /// Warnings produced by the last call to [`build_from_program`].
    ///
    /// [`build_from_program`]: QirBuilder::build_from_program
    pub fn warnings(&self) -> &[Diagnostic] {
        &self.warnings
    }

    /// Lower `main` to a QIR module. Other functions are lowered only where
    /// they are called.
    pub fn build_from_program(&mut self, program: &Program) -> Result<QirModule, Vec<Diagnostic>> {
        let Some(main) = program.functions.iter().find(|f| f.name == "main") else {
            let source = program.source.as_deref().unwrap_or("").trim_end();
            let last = source.lines().last().unwrap_or("");
            let end = Span::new(source.lines().count(), last.chars().count() + 1, 0, 0);
            // Functions for other files, or a program that is not finished?
            let hint = match program.functions.iter().any(|f| f.public) {
                true => "Compile the program that imports this file. `qclang check` also takes a file without `main`",
                false => "The output is the circuit of `main`: add `fn main() -> int { ... return 0; }`",
            };
            return Err(vec![Diagnostic::error(
                Phase::Lowering,
                &end,
                "The program has no `main` function",
                hint,
            )]);
        };
        if let Some(param) = main.params.first() {
            return Err(vec![Diagnostic::error(
                Phase::Lowering,
                &param.span,
                "`main` must not take parameters",
                "Create the values inside `main`, as in `qubit q = |0>;`",
            )]);
        }

        self.add_definitions(program);
        let func = self.build_function(main);
        if !self.errors.is_empty() {
            return Err(std::mem::take(&mut self.errors));
        }
        self.module.add_function(func);
        Ok(self.module.clone())
    }

    fn add_definitions(&mut self, program: &Program) {
        self.types.add_definitions(program);
        for f in &program.functions {
            self.functions.insert(f.name.clone(), Rc::new(f.clone()));
        }
    }

    fn build_function(&mut self, ast_func: &Function) -> QirFunction {
        let return_type = convert_type(&ast_func.return_type);
        let mut func = QirFunction::new(&ast_func.name, Vec::new(), return_type);

        self.scopes = vec![HashMap::new()];
        // On failure the errors are already recorded.
        let _ = self.lower_body(&ast_func.body, &mut func);
        func.add_op(QirOp::Return { value: None });
        self.renumber_cbits(&mut func);
        func
    }

    fn lower_body(&mut self, body: &[Stmt], func: &mut QirFunction) -> Lower<()> {
        for stmt in body {
            if self.lower_stmt(stmt, func)? != Flow::Normal {
                break;
            }
        }
        Ok(())
    }

    /// Lower the body of a user function in place of a call to it.
    fn inline_call(
        &mut self,
        name: &str,
        args: &[Expr],
        at: SourceLoc,
        func: &mut QirFunction,
    ) -> Lower<Val> {
        let Some(callee) = self.functions.get(name).cloned() else {
            return self.fail(
                at,
                format!("Unknown function '{}'", name),
                "Define it, or check the spelling",
            );
        };
        let first_new_qubit = func.next_qubit_id;
        let first_new_op = func.get_current_block_mut().ops.len();
        let mut params = HashMap::new();
        let mut passed = Vec::new();
        for (param, arg) in callee.params.iter().zip(args) {
            let (value, place) = if param.inout {
                // Nothing moves: the caller keeps the qubits.
                let place = self.eval_place(arg, func)?;
                (place.current.clone(), Some(place))
            } else {
                (self.take(arg, func)?, None)
            };
            if callee.has_inout() {
                let at = SourceLoc::from(arg.span());
                let qubits = held_qubits(&value);
                self.check_passed_once(&qubits, place.is_some(), &passed, name, at, func)?;
                passed.push(Passed { qubits, place, at });
            }
            if param.inout {
                self.check_not_moved(&value, arg.span().into(), func)?;
            }
            let value = self.widen(value, &param.ty);
            Self::name_qubits(&param.name, &value, func);
            params.insert(param.name.clone(), value);
        }
        self.check_still_there(&passed, name, first_new_op, func)?;
        let value = self.inline_body(&callee, params, at, func)?;
        // Let the caller name the qubits that this call created.
        let (qubits, _) = resources(&value);
        for q in qubits.iter().filter(|q| q.0 >= first_new_qubit) {
            func.qubit_names.remove(q);
        }
        Ok(value)
    }

    /// Now that loops are unrolled, compare the qubits of an argument with those before it. If
    /// neither of the two is `inout`, the second one has already failed as a moved value.
    fn check_passed_once(
        &mut self,
        qubits: &HashSet<QubitId>,
        inout: bool,
        passed: &[Passed],
        name: &str,
        at: SourceLoc,
        func: &QirFunction,
    ) -> Lower<()> {
        for earlier in passed.iter().filter(|p| inout || p.place.is_some()) {
            if let Some(qubit) = qubits.intersection(&earlier.qubits).min_by_key(|q| q.0) {
                let error = Diagnostic::error(
                    Phase::Ownership,
                    &at.into(),
                    format!(
                        "Qubit '{}' is passed more than once to function '{}'",
                        func.describe_qubit(*qubit),
                        name
                    ),
                    "An `inout` argument needs qubits of its own",
                );
                let detail = format!(" (first passed at line {})", earlier.at.line);
                return self.report(error.relate(&earlier.at.into(), "first passed here", detail));
            }
        }
        Ok(())
    }

    /// An `inout` argument is in use during the whole call, so another argument may not measure or
    /// move it.
    fn check_still_there(
        &mut self,
        passed: &[Passed],
        name: &str,
        first_new_op: usize,
        func: &mut QirFunction,
    ) -> Lower<()> {
        for argument in passed {
            let Some(place) = &argument.place else {
                continue;
            };
            let moved = place.slot(self).and_then(|slot| find_moved(slot));
            let block = func.get_current_block_mut();
            // A function can only measure what has moved into it, so this is a `measure` in the
            // argument itself.
            let measured = (first_new_op..block.ops.len()).find_map(|i| match &block.ops[i] {
                QirOp::Measure { qubit, .. } if argument.qubits.contains(qubit) => {
                    Some((*qubit, block.loc(i).unwrap_or(argument.at)))
                }
                _ => None,
            });
            let (how, (qubit, at)) = match (moved, measured) {
                (Some(moved), _) => ("moved", moved),
                (None, Some(measured)) => ("measured", measured),
                (None, None) => continue,
            };
            let error = Diagnostic::error(
                Phase::Ownership,
                &at.into(),
                format!(
                    "Qubit '{}' is {} while function '{}' uses it",
                    func.describe_qubit(qubit),
                    how,
                    name
                ),
                "An `inout` argument is in use during the whole call. Do this before or after the call",
            );
            let label = format!("passed to '{}' here", name);
            let detail = format!(" (passed to '{}' at line {})", name, argument.at.line);
            return self.report(error.relate(&argument.at.into(), &label, detail));
        }
        Ok(())
    }

    /// Lower the body of `callee`, with values for its parameters.
    fn inline_body(
        &mut self,
        callee: &Function,
        params: HashMap<String, Val>,
        at: SourceLoc,
        func: &mut QirFunction,
    ) -> Lower<Val> {
        let name = callee.name.as_str();
        let call_loc = self.loc;

        self.inlined_calls += 1;
        if self.inlined_calls > MAX_INLINED_CALLS {
            return self.fail(
                at,
                format!("Inlining exceeded {} function calls", MAX_INLINED_CALLS),
                "Each call is pasted into the circuit. Use fewer calls or smaller loops",
            );
        }
        if self.calls.len() == MAX_CALL_DEPTH {
            return self.fail(
                at,
                format!(
                    "Function calls are nested more than {} deep",
                    MAX_CALL_DEPTH
                ),
                "Let one function do the work of several",
            );
        }
        if self.nesting > MAX_CALL_NESTING {
            return self.fail(
                at,
                "This call is nested too deeply inside other calls and expressions",
                "Store the result of a call in a variable before you use it in a long expression",
            );
        }

        // The body sees only its parameters, never the caller's variables.
        let caller_scopes = std::mem::replace(&mut self.scopes, vec![params]);
        let caller_divergence = self.divergence;
        let caller_returned = self.returned.take();
        self.calls.push((name.to_string(), at));
        self.lower_body(&callee.body, func)?;
        self.calls.pop();
        self.scopes = caller_scopes;
        self.loc = call_loc;

        // Every path through the function ends here, so a `return` that depends
        // on a measurement does not affect the caller's next statements.
        self.divergence = caller_divergence;
        let value = match std::mem::replace(&mut self.returned, caller_returned) {
            Some(Val::Runtime) if self.types.is_quantum_type(&callee.return_type) == Ok(true) => {
                return self.fail(
                    at,
                    format!(
                        "Which qubit '{}' returns depends on a measurement result; OpenQASM 3 cannot express this",
                        name
                    ),
                    "Return the same qubit on every path",
                );
            }
            Some(value) => self.widen(value, &callee.return_type),
            None => Val::Tuple(Vec::new()),
        };
        Ok(value)
    }

    /// Apply `merged_cbits` and close the gaps this leaves in the numbering.
    fn renumber_cbits(&self, func: &mut QirFunction) {
        if self.merged_cbits.is_empty() {
            return;
        }
        let numbers = self.cbit_numbers(func);
        func.next_cbit_id -= self.merged_cbits.len();
        let origins = std::mem::take(&mut func.cbit_origins).into_iter();
        let origins = origins.filter(|(id, _)| !self.merged_cbits.contains_key(id));
        func.cbit_origins = origins
            .map(|(id, origin)| (numbers[id.0], origin))
            .collect();
        self.renumber_block(func.get_current_block_mut(), &|id| numbers[id.0]);
    }

    /// The final number of each classical bit, by its number before `renumber_cbits`.
    fn cbit_numbers(&self, func: &QirFunction) -> Vec<CbitId> {
        let mut numbers: Vec<CbitId> = Vec::with_capacity(func.next_cbit_id);
        let mut used = 0;
        for id in (0..func.next_cbit_id).map(CbitId) {
            numbers.push(match self.merged_cbits.get(&id) {
                // A bit is only ever merged into an older one.
                Some(older) => numbers[older.0],
                None => {
                    used += 1;
                    CbitId(used - 1)
                }
            });
        }
        numbers
    }

    fn renumber_block(&self, block: &mut QirBlock, number: &impl Fn(CbitId) -> CbitId) {
        block.retain_ops(
            |op| !matches!(op, QirOp::AllocCbit { cbit, .. } if self.merged_cbits.contains_key(cbit)),
        );
        for op in &mut block.ops {
            match op {
                QirOp::AllocCbit { cbit, .. } | QirOp::Measure { cbit, .. } => {
                    *cbit = number(*cbit);
                }
                QirOp::If {
                    cbit,
                    then_block,
                    else_block,
                    ..
                } => {
                    *cbit = number(*cbit);
                    self.renumber_block(then_block, number);
                    self.renumber_block(else_block, number);
                }
                _ => {}
            }
        }
    }

    // ----------------------------------------------------------------- errors

    fn fail<T>(
        &mut self,
        at: SourceLoc,
        message: impl Into<String>,
        hint: impl Into<String>,
    ) -> Lower<T> {
        let error = Diagnostic::error(Phase::Lowering, &at.into(), message, hint);
        self.report(error)
    }

    fn report<T>(&mut self, mut error: Diagnostic) -> Lower<T> {
        if let Some((name, call)) = self.calls.last() {
            let same_file = error.span.as_ref().is_none_or(|s| s.file == call.file);
            let line = line_of(call.line, same_file);
            let detail = format!(" (in '{name}', called at {line})");
            error = error.relate(
                &(*call).into(),
                &format!("in this call of '{}'", name),
                detail,
            );
        }
        self.errors.push(error);
        Err(Failed)
    }

    /// Guard every quantum operation against run-time-dependent control flow.
    fn check_unconditional(&mut self, at: SourceLoc) -> Lower<()> {
        if let Some(Divergence { what, at: cause }) = self.divergence {
            let elsewhere = "Do it in a statement of its own before this one, or inside an `if`";
            let (what, effect, label, hint) = match what {
                Decider::If => (
                    "`if`",
                    "may return",
                    "this may return first",
                    "Put the operation in an `else` instead",
                ),
                Decider::Loop => (
                    "loop",
                    "may return",
                    "this may return first",
                    "Do the quantum operations before the loop",
                ),
                Decider::And => (
                    "`&&`",
                    "can skip it",
                    "the right side only runs if this is true",
                    elsewhere,
                ),
                Decider::Or => (
                    "`||`",
                    "can skip it",
                    "the right side only runs if this is false",
                    elsewhere,
                ),
            };
            let error = Diagnostic::error(
                Phase::Lowering,
                &at.into(),
                "This quantum operation would run only for some measurement results",
                hint,
            );
            let detail = format!(", because the {} at line {} {}", what, cause.line, effect);
            return self.report(error.relate(&cause.into(), label, detail));
        }
        Ok(())
    }

    // ----------------------------------------------------------------- scopes

    fn lookup(&self, name: &str) -> Option<&Val> {
        self.scopes.iter().rev().find_map(|s| s.get(name))
    }

    fn lookup_mut(&mut self, name: &str) -> Option<&mut Val> {
        self.scopes.iter_mut().rev().find_map(|s| s.get_mut(name))
    }

    fn bind(&mut self, name: &str, value: Val) {
        self.scopes
            .last_mut()
            .expect("scope stack is never empty")
            .insert(name.to_string(), value);
    }

    fn with_scope<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.scopes.push(HashMap::new());
        let r = f(self);
        self.scopes.pop();
        r
    }

    // ------------------------------------------------------------- statements

    /// Append `op` to the current block, tagged with the current source location.
    fn emit(&self, func: &mut QirFunction, op: QirOp) {
        func.add_op_at(op, self.loc);
    }

    /// Record source-level names (`a`, `q[1]`, `p.x`) for the qubits in `value`.
    fn name_qubits(name: &str, value: &Val, func: &mut QirFunction) {
        match value {
            Val::Qubit(q) => {
                func.qubit_names
                    .entry(*q)
                    .or_insert_with(|| name.to_string());
            }
            Val::Array(items) => {
                for (i, v) in items.iter().enumerate() {
                    Self::name_qubits(&format!("{}[{}]", name, i), v, func);
                }
            }
            Val::Tuple(items) => {
                for (i, v) in items.iter().enumerate() {
                    Self::name_qubits(&format!("{}.{}", name, i), v, func);
                }
            }
            Val::Struct(fields) => {
                for (f, v) in fields {
                    Self::name_qubits(&format!("{}.{}", name, f), v, func);
                }
            }
            _ => {}
        }
    }

    /// `name` is the first variable for the qubits and bits in `value` that did not exist `before`,
    /// so the output calls them by its name. Those inside a tuple or struct have no variable of
    /// their own.
    fn claim(&mut self, name: &str, value: &Val, before: (usize, usize), func: &mut QirFunction) {
        let items = match value {
            Val::Array(items) => items.as_slice(),
            value => std::slice::from_ref(value),
        };
        self.claims += 1;
        let origin = || Origin {
            name: name.to_string(),
            run: self.claims,
        };
        for item in items {
            match item {
                Val::Qubit(q) if q.0 >= before.0 => {
                    func.qubit_origins.entry(*q).or_insert_with(origin);
                }
                Val::Cbit(c) if c.0 >= before.1 => {
                    func.cbit_origins.entry(*c).or_insert_with(origin);
                }
                _ => {}
            }
        }
    }

    fn lower_stmt(&mut self, stmt: &Stmt, func: &mut QirFunction) -> Lower<Flow> {
        self.nesting += 1;
        let flow = self.lower_stmt_here(stmt, func);
        self.nesting -= 1;
        flow
    }

    fn lower_stmt_here(&mut self, stmt: &Stmt, func: &mut QirFunction) -> Lower<Flow> {
        let at = SourceLoc::from(stmt.span());
        self.loc = stmt.span().into();
        match stmt {
            Stmt::Let(name, ty, expr, _, _) => {
                let before = (func.next_qubit_id, func.next_cbit_id);
                let value = self.lower_let(ty, expr, at, func)?;
                Self::name_qubits(name, &value, func);
                self.claim(name, &value, before, func);
                self.bind(name, value);
                Ok(Flow::Normal)
            }
            Stmt::Assign(name, expr, _) => {
                let target = Expr::Variable(name.clone(), stmt.span().clone());
                self.lower_assign(&target, &BinaryOp::Assign, expr, at, func)?;
                Ok(Flow::Normal)
            }
            Stmt::Expr(expr, _) => {
                self.eval(expr, func)?;
                Ok(Flow::Normal)
            }
            Stmt::Return(expr, _) => {
                let value = match expr {
                    Some(expr) => self.eval(expr, func)?,
                    None => Val::Tuple(Vec::new()),
                };
                self.returned = Some(match self.returned.take() {
                    Some(earlier) => join(earlier, value).unwrap_or(Val::Runtime),
                    None => value,
                });
                Ok(Flow::Return)
            }
            Stmt::Block(stmts, _) => self.with_scope(|b| {
                for stmt in stmts {
                    let flow = b.lower_stmt(stmt, func)?;
                    if flow != Flow::Normal {
                        return Ok(flow);
                    }
                }
                Ok(Flow::Normal)
            }),
            Stmt::If(cond, then_branch, else_branch, _) => match self.eval(cond, func)? {
                Val::Bool(true) => self.with_scope(|b| b.lower_stmt(then_branch, func)),
                Val::Bool(false) => match else_branch {
                    Some(else_branch) => self.with_scope(|b| b.lower_stmt(else_branch, func)),
                    None => Ok(Flow::Normal),
                },
                condition => {
                    self.loc = stmt.span().into();
                    self.lower_measured_if(condition, then_branch, else_branch.as_deref(), func)
                }
            },
            Stmt::While(cond, body, _) => loop {
                match self.eval(cond, func)? {
                    Val::Bool(false) => return Ok(Flow::Normal),
                    Val::Bool(true) => {
                        self.count_iteration(at)?;
                        match self.with_scope(|b| b.lower_stmt(body, func))? {
                            Flow::Break => return Ok(Flow::Normal),
                            Flow::Return => return Ok(Flow::Return),
                            Flow::Undecided => {
                                return self.leave_undecided_loop(Some(cond), body, at)
                            }
                            Flow::Normal | Flow::Continue => {}
                        }
                    }
                    _ => {
                        self.runtime_region(
                            Some(cond),
                            body,
                            at,
                            "a `while` loop whose condition depends on a measurement result",
                        )?;
                        return Ok(Flow::Normal);
                    }
                }
            },
            Stmt::ForRange(var, start, end, step, body, _)
            | Stmt::QForRange(var, start, end, step, body, _) => {
                let start = self.const_int(start, func, "range() start")?;
                let end = self.const_int(end, func, "range() end")?;
                let step = match step {
                    Some(step) => self.const_int(step, func, "range() step")?,
                    None => 1,
                };
                if step == 0 {
                    return self.fail(
                        at,
                        "range() step must not be zero",
                        "Leave it out to count up by 1, or use -1 to count down",
                    );
                }
                let mut i = start;
                while (step > 0 && i < end) || (step < 0 && i > end) {
                    self.count_iteration(at)?;
                    let flow = self.with_scope(|b| {
                        b.bind(var, Val::Int(i));
                        b.lower_stmt(body, func)
                    })?;
                    match flow {
                        Flow::Break => break,
                        Flow::Return => return Ok(Flow::Return),
                        // The range was calculated once, before the first round.
                        Flow::Undecided => return self.leave_undecided_loop(None, body, at),
                        Flow::Normal | Flow::Continue => {}
                    }
                    i = match i.checked_add(step) {
                        Some(next) => next,
                        None => break,
                    };
                }
                Ok(Flow::Normal)
            }
            Stmt::QIf(..) => self.fail(
                at,
                "`qif` is parsed but not supported",
                "Use a controlled gate such as CNOT, or measure first and use `if`",
            ),
            Stmt::Break(_) => Ok(Flow::Break),
            Stmt::Continue(_) => Ok(Flow::Continue),
            Stmt::TypeAlias(..) | Stmt::StructDef(..) => Ok(Flow::Normal),
        }
    }

    fn count_iteration(&mut self, at: SourceLoc) -> Lower<()> {
        self.iterations += 1;
        if self.iterations > MAX_UNROLLED_ITERATIONS {
            return self.fail(
                at,
                format!(
                    "Loop unrolling exceeded {} iterations; loops must have small compile-time bounds",
                    MAX_UNROLLED_ITERATIONS
                ),
                "Each round is pasted into the circuit. Check that the loop ends, or use a smaller range",
            );
        }
        Ok(())
    }

    /// Lower an `if` that is only decided when the circuit runs.
    fn lower_measured_if(
        &mut self,
        condition: Val,
        then_branch: &Stmt,
        else_branch: Option<&Stmt>,
        func: &mut QirFunction,
    ) -> Lower<Flow> {
        let loc = self.loc;
        let scopes = self.scopes.clone();
        let divergence = self.divergence;
        let then_arm = self.lower_arm(Some(then_branch), func)?;
        self.scopes = scopes;
        self.divergence = divergence;
        let else_arm = self.lower_arm(else_branch, func)?;
        self.loc = loc;

        if then_arm.block.ops.is_empty() && else_arm.block.ops.is_empty() {
            self.warn_classical_only(
                loc,
                "An `if` whose condition depends on a measurement result",
            );
        } else if let Val::Test(cbit, value) = condition {
            self.emit(
                func,
                QirOp::If {
                    cbit,
                    value,
                    then_block: Box::new(then_arm.block),
                    else_block: Box::new(else_arm.block),
                },
            );
        } else {
            return self.fail(
                loc,
                "An `if` with quantum operations can only test one measured bit against 0 or 1",
                "To test several bits, put one `if` inside another. If a variable changed in a loop or branch that a measurement controls, test the measured bit instead",
            );
        }

        self.divergence = then_arm.divergence.or(else_arm.divergence);
        let (then_flow, else_flow) = (then_arm.flow, else_arm.flow);
        if (then_flow == Flow::Return) != (else_flow == Flow::Return) {
            // Only the other branch reaches the code after the `if`.
            self.divergence.get_or_insert(Divergence {
                what: Decider::If,
                at: loc,
            });
            let (scopes, flow) = if then_flow == Flow::Return {
                (else_arm.scopes, else_flow)
            } else {
                (then_arm.scopes, then_flow)
            };
            self.scopes = scopes;
            return Ok(flow);
        }
        self.scopes = self.join_scopes(then_arm.scopes, else_arm.scopes, loc)?;
        Ok(if then_flow == else_flow {
            then_flow
        } else {
            Flow::Undecided
        })
    }

    fn lower_arm(&mut self, branch: Option<&Stmt>, func: &mut QirFunction) -> Lower<Arm> {
        let outer = func.current_block;
        let inner = func.create_block();
        func.switch_to_block(inner);
        self.arm_depth += 1;
        let flow = match branch {
            Some(branch) => self.with_scope(|b| b.lower_stmt(branch, func))?,
            None => Flow::Normal,
        };
        self.arm_depth -= 1;
        func.switch_to_block(outer);
        Ok(Arm {
            block: func.blocks.remove(&inner).expect("created above"),
            flow,
            scopes: std::mem::take(&mut self.scopes),
            divergence: self.divergence.take(),
        })
    }

    /// The variables after an `if` that ended with either `a` or `b`.
    fn join_scopes(&mut self, a: Scopes, mut b: Scopes, at: SourceLoc) -> Lower<Scopes> {
        let mut joined = Vec::new();
        for (a, b) in a.into_iter().zip(&mut b) {
            let mut scope = HashMap::new();
            for (name, value) in a {
                let other = b.remove(&name).unwrap_or(Val::Runtime);
                match join(value, other) {
                    Some(value) => scope.insert(name, value),
                    None => {
                        return self.fail(
                            at,
                            format!(
                                "Which qubit or measurement result '{}' holds after this `if` depends on a measurement; OpenQASM 3 cannot express this",
                                name
                            ),
                            "Use the same qubit or bit in both branches, or finish the work inside the `if`",
                        )
                    }
                };
            }
            joined.push(scope);
        }
        Ok(joined)
    }

    /// Leave a loop in which a measurement decides about a `break` or
    /// `continue`: how often the rest of the body runs is not known.
    fn leave_undecided_loop(
        &mut self,
        cond: Option<&Expr>,
        body: &Stmt,
        at: SourceLoc,
    ) -> Lower<Flow> {
        self.runtime_region(
            cond,
            body,
            at,
            "a loop with a `break` or `continue` that depends on a measurement result",
        )?;
        Ok(Flow::Normal)
    }

    /// A loop body that runs a number of times that depends on run-time data, and with it the
    /// condition `cond` of a `while`. They are accepted only without quantum operations; any
    /// classical variable they assign becomes run-time valued.
    fn runtime_region(
        &mut self,
        cond: Option<&Expr>,
        body: &Stmt,
        at: SourceLoc,
        what: &str,
    ) -> Lower<()> {
        let hint = "Use a `for` loop with a fixed range and an `if` on the result inside it";
        let mut effects = Effects::default();
        if let Some(cond) = cond {
            effects.expr(cond);
            if self.is_quantum(&effects) {
                return self.fail(
                    cond.span().into(),
                    "Quantum operations in the condition of a loop that a measurement controls are not supported by the OpenQASM 3 backend",
                    hint,
                );
            }
        }
        effects.stmt(body);
        if self.is_quantum(&effects) {
            return self.fail(
                at,
                format!(
                    "Quantum operations inside {} are not supported by the OpenQASM 3 backend",
                    what
                ),
                hint,
            );
        }
        for name in effects.assigned {
            match self.lookup_mut(name) {
                Some(slot) if !resources(slot).1.is_empty() => {
                    return self.fail(at, CBIT_VALUE, CBIT_HINT)
                }
                Some(slot) => *slot = Val::Runtime,
                None => {}
            }
        }
        if effects.returns {
            self.returned = Some(Val::Runtime);
            self.divergence.get_or_insert(Divergence {
                what: Decider::Loop,
                at,
            });
        }
        self.warn_classical_only(at, &capitalize(what));
        Ok(())
    }

    /// Is there a quantum operation, here or in the functions that are called? A function that takes
    /// a qubit counts as one, because the qubit moves.
    fn is_quantum(&self, effects: &Effects) -> bool {
        let mut quantum = effects.quantum;
        let mut calls = effects.calls.clone();
        let mut seen = HashSet::new();
        while let (false, Some(name)) = (quantum, calls.pop()) {
            if !seen.insert(name) {
                continue;
            }
            let Some(callee) = self.functions.get(name) else {
                return true;
            };
            let takes_qubits = |p: &Param| self.types.is_quantum_type(&p.ty).unwrap_or(true);
            let mut inner = Effects::default();
            callee.body.iter().for_each(|stmt| inner.stmt(stmt));
            quantum = inner.quantum || callee.params.iter().any(takes_qubits);
            calls.append(&mut inner.calls);
        }
        quantum
    }

    fn warn_classical_only(&mut self, at: SourceLoc, what: &str) {
        let warning = Diagnostic::warning(
            Phase::Lowering,
            &at.into(),
            format!(
                "{} only affects classical values; it is not represented in the OpenQASM output",
                what
            ),
            "Compute these values from the measured bits after the circuit has run",
        );
        if !self.warnings.contains(&warning) {
            self.warnings.push(warning);
        }
    }

    fn lower_let(
        &mut self,
        ty: &Type,
        expr: &Expr,
        at: SourceLoc,
        func: &mut QirFunction,
    ) -> Lower<Val> {
        match (ty, expr) {
            // Also for a register of size 1, whose literal alone is a qubit.
            (Type::Qreg(_), Expr::LiteralQubit(literal, _)) => {
                self.check_unconditional(at)?;
                let qubits = literal
                    .bits
                    .iter()
                    .map(|b| Val::Qubit(self.alloc_qubit(*b == 1, func)))
                    .collect();
                Ok(Val::Array(qubits))
            }
            // Has no initializer: the type checker rejects one.
            (Type::Array(elem, size), _) => {
                let elems = (0..*size)
                    .map(|_| match elem.as_ref() {
                        Type::Cbit => Val::Cbit(self.alloc_cbit(func)),
                        Type::Float => Val::Float(0.0),
                        Type::Bool => Val::Bool(false),
                        Type::String => Val::Str(String::new()),
                        _ => Val::Int(0),
                    })
                    .collect();
                Ok(Val::Array(elems))
            }
            _ => match (self.types.resolve_type(ty), self.take(expr, func)?) {
                // Bits start as 0: allocate one that can receive a result later.
                (Ok(Type::Cbit), Val::Int(0)) => Ok(Val::Cbit(self.alloc_cbit(func))),
                (Ok(Type::Cbit), Val::Int(_)) => self.fail(at, CBIT_VALUE, CBIT_HINT),
                (_, value) => Ok(self.widen(value, ty)),
            },
        }
    }

    /// The implicit int -> float conversion that the type checker allows.
    fn widen(&self, value: Val, ty: &Type) -> Val {
        match (value, self.types.resolve_type(ty)) {
            (Val::Int(i), Ok(Type::Float)) => Val::Float(i as f64),
            (Val::Tuple(items), Ok(Type::Tuple(types))) => Val::Tuple(
                items
                    .into_iter()
                    .zip(&types)
                    .map(|(item, ty)| self.widen(item, ty))
                    .collect(),
            ),
            (value, _) => value,
        }
    }

    /// Evaluate an expression whose value gets another name: in a `let`, as an
    /// argument, or inside a tuple or struct. This moves the qubits it holds.
    fn take(&mut self, expr: &Expr, func: &mut QirFunction) -> Lower<Val> {
        let value = self.eval(expr, func)?;
        // A stored condition is about the result its bit holds now, so a later
        // measurement has to go into another bit.
        if let Val::Test(cbit, _) = value {
            self.shared_cbits.insert(cbit);
        }
        // The value of a gate or an assignment is its operand or target.
        if expr.is_place() || matches!(expr, Expr::GateApply(..) | Expr::BinaryOp(..)) {
            let (qubits, cbits) = resources(&value);
            self.shared_cbits.extend(cbits);
            if !qubits.is_empty() {
                for slot in self.scopes.iter_mut().flat_map(|s| s.values_mut()) {
                    mark_moved(slot, &qubits, expr.span().into());
                }
            }
        }
        Ok(value)
    }

    fn alloc_qubit(&mut self, one: bool, func: &mut QirFunction) -> QubitId {
        let qubit = func.allocate_qubit();
        self.emit(
            func,
            QirOp::AllocQubit {
                qubit,
                init_state: Some(if one { BitState::One } else { BitState::Zero }),
            },
        );
        qubit
    }

    fn alloc_cbit(&mut self, func: &mut QirFunction) -> CbitId {
        let cbit = func.allocate_cbit();
        self.emit(
            func,
            QirOp::AllocCbit {
                cbit,
                init_value: Some(0),
            },
        );
        self.cbit_depth.insert(cbit, self.arm_depth);
        cbit
    }

    fn emit_measure(&mut self, qubit: QubitId, cbit: CbitId, func: &mut QirFunction) {
        let on_every_path = self.cbit_depth[&cbit] == self.arm_depth;
        *self.measured_cbits.entry(cbit).or_default() |= on_every_path;
        self.emit(func, QirOp::Measure { qubit, cbit });
    }

    // ----------------------------------------------------------- assignments

    fn lower_assign(
        &mut self,
        target: &Expr,
        op: &BinaryOp,
        rhs: &Expr,
        at: SourceLoc,
        func: &mut QirFunction,
    ) -> Lower<Val> {
        // Evaluate the target once: its index may contain a call.
        let place = self.eval_place(target, func)?;
        if let Val::Cbit(slot) = place.current {
            if *op != BinaryOp::Assign {
                return self.fail(at, CBIT_VALUE, CBIT_HINT);
            }
            let before = (func.next_qubit_id, func.next_cbit_id);
            let cbit = self.assign_cbit(slot, rhs, at, func)?;
            self.claim(&place.root, &Val::Cbit(cbit), before, func);
            if let Some(slot) = place.slot(self) {
                *slot = Val::Cbit(cbit);
            }
            return Ok(Val::Cbit(cbit));
        }

        let new_value = self.eval(rhs, func)?;
        let new_value = match op.compound() {
            None => new_value,
            Some(arith) => {
                let current = place.slot(self).cloned().unwrap_or(Val::Runtime);
                self.fold_binary(&arith, current, new_value, at)?
            }
        };

        if let Val::Test(cbit, _) = new_value {
            self.shared_cbits.insert(cbit);
        }
        match place.slot(self) {
            Some(slot) => {
                *slot = widen_like(slot, new_value.clone());
                Ok(new_value)
            }
            None => self.fail(
                at,
                "Unsupported assignment target",
                "Assign to a variable, an element or a field",
            ),
        }
    }

    /// Store the value of `rhs` in a classical bit, and return the bit that
    /// holds it. This is `slot` itself, unless its old result has another name.
    fn assign_cbit(
        &mut self,
        slot: CbitId,
        rhs: &Expr,
        at: SourceLoc,
        func: &mut QirFunction,
    ) -> Lower<CbitId> {
        if let Expr::Measure(arg, _) = rhs {
            let qubit = self.qubit_operand(arg, at, func)?;
            self.check_unconditional(at)?;
            self.loc = rhs.span().into();
            let cbit = if self.shared_cbits.contains(&slot) {
                self.alloc_cbit(func)
            } else {
                slot
            };
            self.emit_measure(qubit, cbit, func);
            return Ok(cbit);
        }

        let first_new = func.next_cbit_id;
        match self.eval(rhs, func)? {
            Val::Cbit(same) if same == slot => Ok(slot),
            // A result measured by the call on the right: nothing else uses it.
            Val::Cbit(new)
                if matches!(rhs, Expr::Call(..))
                    && new.0 >= first_new
                    && self.measured_cbits.contains_key(&new)
                    && !self.shared_cbits.contains(&new) =>
            {
                // On a path that did not measure `new` it is 0, but `slot`
                // could still hold an older result.
                if self.shared_cbits.contains(&slot) || !self.measured_cbits[&new] {
                    return Ok(new);
                }
                self.merged_cbits.insert(new, slot);
                let on_every_path = self.cbit_depth[&slot] == self.arm_depth;
                *self.measured_cbits.entry(slot).or_default() |= on_every_path;
                Ok(slot)
            }
            _ => self.fail(at, CBIT_VALUE, CBIT_HINT),
        }
    }

    /// Resolve an lvalue to a description of where it lives.
    fn eval_place(&mut self, target: &Expr, func: &mut QirFunction) -> Lower<Place> {
        let at = SourceLoc::from(target.span());
        match target {
            Expr::Variable(name, _) => match self.lookup(name).cloned() {
                Some(current) => Ok(Place {
                    root: name.clone(),
                    path: Vec::new(),
                    current,
                }),
                None => self.fail(
                    at,
                    format!("Unknown variable '{}'", name),
                    "Declare it first, or check the spelling",
                ),
            },
            Expr::Index(base, index, _) => {
                let mut place = self.eval_place(base, func)?;
                let idx = self.const_int(index, func, "an index")?;
                let elem = match &place.current {
                    Val::Array(items) => {
                        match usize::try_from(idx).ok().and_then(|i| items.get(i)) {
                            Some(v) => v.clone(),
                            None => {
                                return self.fail(
                                    at,
                                    format!(
                                        "Index {} is out of bounds for size {}",
                                        idx,
                                        items.len()
                                    ),
                                    bounds_hint(items.len()),
                                )
                            }
                        }
                    }
                    _ => {
                        return self.fail(
                            at,
                            "Cannot index this value",
                            "Only registers and arrays have elements",
                        )
                    }
                };
                place.path.push(PathSeg::Index(idx as usize));
                place.current = elem;
                Ok(place)
            }
            Expr::MemberAccess(base, field, _) => {
                let mut place = self.eval_place(base, func)?;
                match member(&place.current, field) {
                    Some(v) => {
                        place.path.push(PathSeg::Field(field.clone()));
                        place.current = v;
                        Ok(place)
                    }
                    None => self.fail(
                        at,
                        format!("Cannot access field '{}'", field),
                        "Only structs and tuples have fields",
                    ),
                }
            }
            _ => self.fail(
                at,
                "Unsupported assignment target",
                "Assign to a variable, an element or a field",
            ),
        }
    }

    // ------------------------------------------------------------ expressions

    fn const_int(&mut self, expr: &Expr, func: &mut QirFunction, what: &str) -> Lower<i64> {
        match self.eval(expr, func)? {
            Val::Int(i) => Ok(i),
            _ => self.fail(
                expr.span().into(),
                format!(
                    "{} must be a compile-time integer constant",
                    capitalize(what)
                ),
                "Its value must be known before the circuit runs, so it cannot depend on a measurement",
            ),
        }
    }

    fn eval(&mut self, expr: &Expr, func: &mut QirFunction) -> Lower<Val> {
        self.nesting += 1;
        let value = self.eval_here(expr, func);
        self.nesting -= 1;
        value
    }

    fn eval_here(&mut self, expr: &Expr, func: &mut QirFunction) -> Lower<Val> {
        let at = SourceLoc::from(expr.span());
        match expr {
            Expr::LiteralInt(v, _) => Ok(Val::Int(*v)),
            Expr::LiteralFloat(v, _) => Ok(Val::Float(*v)),
            Expr::LiteralBool(v, _) => Ok(Val::Bool(*v)),
            Expr::LiteralString(v, _) => Ok(Val::Str(v.clone())),
            Expr::LiteralQubit(bits, _) => {
                self.check_unconditional(at)?;
                if bits.bits.len() == 1 {
                    Ok(Val::Qubit(self.alloc_qubit(bits.bits[0] == 1, func)))
                } else {
                    let qubits = bits
                        .bits
                        .iter()
                        .map(|b| Val::Qubit(self.alloc_qubit(*b == 1, func)))
                        .collect();
                    Ok(Val::Array(qubits))
                }
            }
            _ if expr.is_place() => {
                let value = self.eval_place(expr, func)?.current;
                self.check_not_moved(&value, at, func)?;
                Ok(value)
            }
            Expr::Variable(name, _) => self.fail(
                at,
                format!("Unknown variable '{}'", name),
                "Declare it first, or check the spelling",
            ),
            Expr::BinaryOp(lhs, op, rhs, _) => match op {
                BinaryOp::Assign
                | BinaryOp::AddAssign
                | BinaryOp::SubAssign
                | BinaryOp::MulAssign
                | BinaryOp::DivAssign => self.lower_assign(lhs, op, rhs, at, func),
                BinaryOp::AndAnd => match self.eval(lhs, func)? {
                    Val::Bool(false) => Ok(Val::Bool(false)),
                    Val::Bool(true) => self.eval(rhs, func),
                    measured => {
                        let r = self.eval_skippable(rhs, Decider::And, lhs.span().into(), func)?;
                        self.fold_binary(op, measured, r, at)
                    }
                },
                BinaryOp::OrOr => match self.eval(lhs, func)? {
                    Val::Bool(true) => Ok(Val::Bool(true)),
                    Val::Bool(false) => self.eval(rhs, func),
                    measured => {
                        let r = self.eval_skippable(rhs, Decider::Or, lhs.span().into(), func)?;
                        self.fold_binary(op, measured, r, at)
                    }
                },
                BinaryOp::Add
                | BinaryOp::Sub
                | BinaryOp::Mul
                | BinaryOp::Div
                | BinaryOp::Eq
                | BinaryOp::Neq
                | BinaryOp::Lt
                | BinaryOp::Gt
                | BinaryOp::Le
                | BinaryOp::Ge
                | BinaryOp::And
                | BinaryOp::Or
                | BinaryOp::Xor => {
                    let l = self.eval(lhs, func)?;
                    // The right side may measure into the same bit again.
                    let mut effects = Effects::default();
                    effects.expr(rhs);
                    if effects.quantum || !effects.calls.is_empty() {
                        self.shared_cbits.extend(bit_of(&l));
                    }
                    let r = self.eval(rhs, func)?;
                    self.fold_binary(op, l, r, at)
                }
            },
            Expr::UnaryOp(op, operand, _) => match (op, self.eval(operand, func)?) {
                (UnaryOp::Neg, Val::Int(i)) => match i.checked_neg() {
                    Some(v) => Ok(Val::Int(v)),
                    None => self.fail(at, "Integer overflow in negation", INT_RANGE),
                },
                (UnaryOp::Neg, Val::Float(f)) => Ok(Val::Float(-f)),
                (UnaryOp::Not, Val::Bool(b)) => Ok(Val::Bool(!b)),
                (UnaryOp::Not, Val::Test(cbit, value)) => Ok(Val::Test(cbit, !value)),
                (_, Val::Runtime) | (_, Val::Cbit(_)) => Ok(Val::Runtime),
                (op, _) => self.fail(
                    at,
                    format!("Unsupported unary operator {:?}", op),
                    "Use `-` on numbers and `!` on bool",
                ),
            },
            Expr::Call(name, args, _) => self.inline_call(name, args, at, func),
            Expr::Measure(arg, _) => {
                let qubit = self.qubit_operand(arg, at, func)?;
                self.check_unconditional(at)?;
                self.loc = expr.span().into();
                let cbit = self.alloc_cbit(func);
                self.emit_measure(qubit, cbit, func);
                Ok(Val::Cbit(cbit))
            }
            Expr::GateApply(gate, args, span) => self.lower_gate(gate, args, span.into(), func),
            Expr::Index(base, index, _) => {
                let base = self.eval(base, func)?;
                let idx = self.const_int(index, func, "an index")?;
                match base {
                    Val::Array(items) => {
                        match usize::try_from(idx).ok().and_then(|i| items.get(i)) {
                            Some(v) => Ok(v.clone()),
                            None => self.fail(
                                at,
                                format!("Index {} is out of bounds for size {}", idx, items.len()),
                                bounds_hint(items.len()),
                            ),
                        }
                    }
                    _ => self.fail(
                        at,
                        "Cannot index this value",
                        "Only registers and arrays have elements",
                    ),
                }
            }
            Expr::MemberAccess(base, field, _) => {
                let base = self.eval(base, func)?;
                match member(&base, field) {
                    Some(v) => Ok(v),
                    None => self.fail(
                        at,
                        format!("Cannot access field '{}'", field),
                        "Only structs and tuples have fields",
                    ),
                }
            }
            Expr::Tuple(items, _) => {
                let mut vals = Vec::new();
                for item in items {
                    vals.push(self.take(item, func)?);
                }
                Ok(Val::Tuple(vals))
            }
            Expr::StructLiteral(struct_name, fields, _) => {
                let def = self.types.get_struct_def(struct_name).cloned();
                let mut vals = Vec::new();
                for (name, value) in fields {
                    let mut value = self.take(value, func)?;
                    if let Some(f) = def.iter().flat_map(|d| &d.fields).find(|f| f.name == *name) {
                        value = self.widen(value, &f.ty);
                    }
                    vals.push((name.clone(), value));
                }
                Ok(Val::Struct(vals))
            }
        }
    }

    /// The right side of `&&` or `||` when the left side, at `at`, depends on a measurement. It is
    /// like the body of an `if` that is only decided when the circuit runs: a quantum operation
    /// would have to be conditional, and what is assigned here may keep its old value.
    fn eval_skippable(
        &mut self,
        expr: &Expr,
        what: Decider,
        at: SourceLoc,
        func: &mut QirFunction,
    ) -> Lower<Val> {
        let skipped = self.scopes.clone();
        let divergence = self.divergence;
        self.divergence.get_or_insert(Divergence { what, at });
        let value = self.eval(expr, func)?;
        self.divergence = divergence;
        let ran = std::mem::take(&mut self.scopes);
        self.scopes = self.join_scopes(ran, skipped, at)?;
        Ok(value)
    }

    fn check_not_moved(&mut self, value: &Val, at: SourceLoc, func: &QirFunction) -> Lower<()> {
        let Some((qubit, moved_at)) = find_moved(value) else {
            return Ok(());
        };
        let error = Diagnostic::error(
            Phase::Ownership,
            &at.into(),
            format!(
                "Use of moved quantum value '{}'",
                func.describe_qubit(qubit)
            ),
            "Quantum values cannot be copied (no-cloning); use the new binding instead",
        );
        let detail = format!(" (moved at line {})", moved_at.line);
        self.report(error.relate(&moved_at.into(), "moved here", detail))
    }

    fn fold_binary(&mut self, op: &BinaryOp, l: Val, r: Val, at: SourceLoc) -> Lower<Val> {
        use Val::*;
        let is_runtime = |v: &Val| matches!(v, Runtime | Cbit(_) | Test(..));
        if is_runtime(&l) || is_runtime(&r) {
            return self.fold_test(op, l, r, at);
        }
        let as_f = |v: &Val| match v {
            Int(i) => Some(*i as f64),
            Float(f) => Some(*f),
            _ => None,
        };
        let float = |calculate: fn(f64, f64) -> f64| {
            let sides = as_f(&l).zip(as_f(&r));
            sides.map(|(a, b)| Float(calculate(a, b)))
        };
        let compare = |holds: fn(Ordering) -> bool| {
            let order = match (&l, &r) {
                (Int(a), Int(b)) => Some(a.cmp(b)),
                _ => as_f(&l).zip(as_f(&r)).and_then(|(a, b)| a.partial_cmp(&b)),
            };
            order.map(|order| Bool(holds(order)))
        };
        let result = match (op, &l, &r) {
            (BinaryOp::Add, Int(a), Int(b)) => a.checked_add(*b).map(Int),
            (BinaryOp::Sub, Int(a), Int(b)) => a.checked_sub(*b).map(Int),
            (BinaryOp::Mul, Int(a), Int(b)) => a.checked_mul(*b).map(Int),
            (BinaryOp::Div, Int(_), Int(0)) => {
                return self.fail(
                    at,
                    "Division by zero",
                    "Check that the right side is not 0 before dividing",
                )
            }
            (BinaryOp::Div, Int(a), Int(b)) => a.checked_div(*b).map(Int),
            (BinaryOp::Add, _, _) => float(|a, b| a + b),
            (BinaryOp::Sub, _, _) => float(|a, b| a - b),
            (BinaryOp::Mul, _, _) => float(|a, b| a * b),
            (BinaryOp::Div, _, _) => float(|a, b| a / b),
            (BinaryOp::Eq | BinaryOp::Neq, _, _) => Some(match equal(&l, &r) {
                Some(eq) => Bool(eq == (*op == BinaryOp::Eq)),
                None => Runtime,
            }),
            (BinaryOp::Lt, _, _) => compare(Ordering::is_lt),
            (BinaryOp::Gt, _, _) => compare(Ordering::is_gt),
            (BinaryOp::Le, _, _) => compare(Ordering::is_le),
            (BinaryOp::Ge, _, _) => compare(Ordering::is_ge),
            (BinaryOp::And | BinaryOp::AndAnd, Bool(a), Bool(b)) => Some(Bool(*a && *b)),
            (BinaryOp::Or | BinaryOp::OrOr, Bool(a), Bool(b)) => Some(Bool(*a || *b)),
            (BinaryOp::Xor, Bool(a), Bool(b)) => Some(Bool(*a ^ *b)),
            // The type checker allows only bool here, and assignments go to `lower_assign`.
            (BinaryOp::And | BinaryOp::Or | BinaryOp::Xor, _, _) => None,
            (BinaryOp::AndAnd | BinaryOp::OrOr, _, _) => None,
            (
                BinaryOp::Assign
                | BinaryOp::AddAssign
                | BinaryOp::SubAssign
                | BinaryOp::MulAssign
                | BinaryOp::DivAssign,
                _,
                _,
            ) => None,
        };
        match result {
            Some(v) => Ok(v),
            None => match (op, &l, &r) {
                (BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div, Int(_), Int(_)) => {
                    let message = format!("The result of `{}` does not fit into an int", op);
                    self.fail(at, message, INT_RANGE)
                }
                _ => self.fail(
                    at,
                    format!("Cannot evaluate `{}` on these values", op),
                    "Compare a measured bit with 0 or 1 first, and check floats for a division by zero",
                ),
            },
        }
    }

    /// Fold an operation on run-time data. If it depends on a single classical
    /// bit, working it out for both values of the bit gives the exact result.
    fn fold_test(&mut self, op: &BinaryOp, l: Val, r: Val, at: SourceLoc) -> Lower<Val> {
        let mut bits: Vec<CbitId> = [&l, &r].into_iter().filter_map(bit_of).collect();
        bits.dedup();
        if bits.len() != 1 || l == Val::Runtime || r == Val::Runtime {
            return Ok(Val::Runtime);
        }
        let given = |v: &Val, bit: bool| match v {
            Val::Cbit(_) => Val::Int(bit as i64),
            Val::Test(_, value) => Val::Bool(bit == *value),
            v => v.clone(),
        };
        let if_one = self.fold_binary(op, given(&l, true), given(&r, true), at)?;
        let if_zero = self.fold_binary(op, given(&l, false), given(&r, false), at)?;
        Ok(match (if_one, if_zero) {
            (Val::Bool(one), Val::Bool(zero)) if one != zero => Val::Test(bits[0], one),
            (one, zero) => join(one, zero).unwrap_or(Val::Runtime),
        })
    }

    /// Evaluate an expression that must denote exactly one qubit.
    fn qubit_operand(
        &mut self,
        expr: &Expr,
        at: SourceLoc,
        func: &mut QirFunction,
    ) -> Lower<QubitId> {
        match self.eval(expr, func)? {
            Val::Qubit(q) => Ok(q),
            Val::Array(_) => self.fail(
                at,
                "Expected a single qubit but found a register",
                "Index it, e.g. q[0]",
            ),
            other => self.fail(
                at,
                format!(
                    "Operand does not resolve to a qubit (found {})",
                    describe(&other)
                ),
                "Pass a qubit here",
            ),
        }
    }

    fn lower_gate(
        &mut self,
        gate: &AstGate,
        args: &[Expr],
        at: SourceLoc,
        func: &mut QirFunction,
    ) -> Lower<Val> {
        let mut angles = Vec::new();
        for a in gate.angles() {
            angles.push(match self.eval(a, func)? {
                Val::Int(i) => i as f64,
                Val::Float(f) if f.is_finite() => f,
                Val::Float(_) => {
                    return self.fail(
                        a.span().into(),
                        "Rotation angle is not a finite number",
                        "Check the calculation for a division by zero or an overflow",
                    )
                },
                _ => {
                    return self.fail(
                        a.span().into(),
                        "Rotation angle must be a compile-time numeric constant",
                        "It cannot depend on a measurement; use an `if` with a fixed angle in each branch",
                    )
                }
            });
        }
        let qir_gates = match QirGate::from_ast_gate(gate, &angles) {
            Some(gates) => gates,
            None => return self.fail(at, "Unsupported gate", "Use one of the built-in gates"),
        };

        let mut operands = Vec::new();
        for arg in args {
            operands.push(self.eval(arg, func)?);
        }

        // Operand evaluation may have moved `self.loc`; tag the gate with its own position.
        self.loc = at;

        // Single-qubit gate on a whole register: apply it to every element.
        if operands.len() == 1 {
            if let Val::Array(items) = &operands[0] {
                let mut qubits = Vec::new();
                for item in items {
                    match item {
                        Val::Qubit(q) => qubits.push(*q),
                        other => {
                            return self.fail(
                                at,
                                format!(
                                    "Gate operand does not resolve to a qubit (found {})",
                                    describe(other)
                                ),
                                "Pass a qubit here",
                            )
                        }
                    }
                }
                self.check_unconditional(at)?;
                for q in &qubits {
                    self.emit_gates(&qir_gates, &[*q], func);
                }
                return Ok(operands.remove(0));
            }
        }

        let mut qubits = Vec::new();
        for op in &operands {
            match op {
                Val::Qubit(q) => {
                    if qubits.contains(q) {
                        return self.fail(
                            at,
                            format!(
                                "The same qubit '{}' is passed more than once to one gate",
                                func.describe_qubit(*q)
                            ),
                            "A multi-qubit gate needs distinct qubits",
                        );
                    }
                    qubits.push(*q)
                }
                other => {
                    return self.fail(
                        at,
                        format!(
                            "Gate operand does not resolve to a qubit (found {})",
                            describe(other)
                        ),
                        "Pass a qubit here",
                    )
                }
            }
        }
        if qubits.len() != gate.arity() {
            return self.fail(
                at,
                format!(
                    "Gate expects {}, got {}",
                    plural(gate.arity(), "qubit"),
                    qubits.len()
                ),
                "Pass one qubit for each",
            );
        }

        self.check_unconditional(at)?;
        self.emit_gates(&qir_gates, &qubits, func);
        Ok(Val::Qubit(qubits[0]))
    }

    fn emit_gates(&self, gates: &[QirGate], qubits: &[QubitId], func: &mut QirFunction) {
        for gate in gates {
            self.emit(
                func,
                QirOp::ApplyGate {
                    gate: gate.clone(),
                    args: qubits.iter().map(|q| QirValue::Qubit(*q)).collect(),
                    result: None,
                },
            );
        }
    }
}

// --------------------------------------------------------------- lvalue paths

enum PathSeg {
    Index(usize),
    Field(String),
}

struct Place {
    root: String,
    path: Vec<PathSeg>,
    current: Val,
}

impl Place {
    /// Mutable reference to the storage this place denotes.
    fn slot<'a>(&self, builder: &'a mut QirBuilder) -> Option<&'a mut Val> {
        let mut slot = builder.lookup_mut(&self.root)?;
        for seg in &self.path {
            slot = match (slot, seg) {
                (Val::Array(items) | Val::Tuple(items), PathSeg::Index(i)) => items.get_mut(*i)?,
                (Val::Tuple(items), PathSeg::Field(f)) => {
                    items.get_mut(f.parse::<usize>().ok()?)?
                }
                (Val::Struct(fields), PathSeg::Field(f)) => {
                    &mut fields.iter_mut().find(|(n, _)| n == f)?.1
                }
                _ => return None,
            };
        }
        Some(slot)
    }
}

const INT_RANGE: &str = "An int holds 64 bits; use float for larger numbers";
const CBIT_VALUE: &str = "A cbit can only start as 0 or receive a measurement result; copying another cbit or a number into it cannot be written in the OpenQASM 3 output";
const CBIT_HINT: &str = "Use the first cbit itself, or keep the value in an `int` or `bool`";

/// An argument of a function that has `inout` parameters.
struct Passed {
    qubits: HashSet<QubitId>,
    /// Where an `inout` argument lives.
    place: Option<Place>,
    at: SourceLoc,
}

/// The values directly inside a compound value.
fn parts(v: &Val) -> Vec<&Val> {
    match v {
        Val::Array(items) | Val::Tuple(items) => items.iter().collect(),
        Val::Struct(fields) => fields.iter().map(|(_, v)| v).collect(),
        _ => Vec::new(),
    }
}

/// Every qubit and classical bit held by a value.
fn resources(v: &Val) -> (HashSet<QubitId>, HashSet<CbitId>) {
    let (mut qubits, mut cbits) = (HashSet::new(), HashSet::new());
    let mut todo = vec![v];
    while let Some(v) = todo.pop() {
        match v {
            Val::Qubit(q) => drop(qubits.insert(*q)),
            Val::Cbit(c) => drop(cbits.insert(*c)),
            _ => todo.extend(parts(v)),
        }
    }
    (qubits, cbits)
}

/// Every qubit of a value, also those that have moved out of it.
fn held_qubits(v: &Val) -> HashSet<QubitId> {
    match v {
        Val::Qubit(q) | Val::Moved(q, _) => HashSet::from([*q]),
        _ => parts(v).into_iter().flat_map(held_qubits).collect(),
    }
}

/// The value of something that is `a` or `b`, depending on a measurement.
/// `None` if these are different qubits or classical bits.
fn join(a: Val, b: Val) -> Option<Val> {
    match (a, b) {
        (a, b) if a == b => Some(a),
        (moved @ Val::Moved(..), _) | (_, moved @ Val::Moved(..)) => Some(moved),
        (Val::Array(a), Val::Array(b)) => join_all(a, b).map(Val::Array),
        (Val::Tuple(a), Val::Tuple(b)) => join_all(a, b).map(Val::Tuple),
        // Fields are in the order in which they were written.
        (Val::Struct(a), b @ Val::Struct(_)) => a
            .into_iter()
            .map(|(name, value)| Some((name.clone(), join(value, member(&b, &name)?)?)))
            .collect::<Option<_>>()
            .map(Val::Struct),
        (a, b) => {
            let holds_none = |v: &Val| {
                let (qubits, cbits) = resources(v);
                qubits.is_empty() && cbits.is_empty() && find_moved(v).is_none()
            };
            (holds_none(&a) && holds_none(&b)).then_some(Val::Runtime)
        }
    }
}

fn join_all(a: Vec<Val>, b: Vec<Val>) -> Option<Vec<Val>> {
    a.into_iter().zip(b).map(|(a, b)| join(a, b)).collect()
}

/// Whether two values are equal, or `None` if that depends on a measurement.
fn equal(a: &Val, b: &Val) -> Option<bool> {
    let pairs: Vec<(Val, Val)> = match (a, b) {
        (Val::Runtime | Val::Cbit(_) | Val::Test(..), _)
        | (_, Val::Runtime | Val::Cbit(_) | Val::Test(..)) => return None,
        (Val::Int(i), Val::Float(f)) | (Val::Float(f), Val::Int(i)) => {
            return Some(*i as f64 == *f);
        }
        (Val::Array(a), Val::Array(b)) | (Val::Tuple(a), Val::Tuple(b)) => {
            a.iter().cloned().zip(b.iter().cloned()).collect()
        }
        (Val::Struct(fields), _) => fields
            .iter()
            .filter_map(|(name, value)| Some((value.clone(), member(b, name)?)))
            .collect(),
        _ => return Some(a == b),
    };
    let results: Vec<Option<bool>> = pairs.iter().map(|(a, b)| equal(a, b)).collect();
    if results.contains(&Some(false)) {
        Some(false)
    } else if results.contains(&None) {
        None
    } else {
        Some(true)
    }
}

/// The classical bit that a value is, or tests.
fn bit_of(v: &Val) -> Option<CbitId> {
    match v {
        Val::Cbit(cbit) | Val::Test(cbit, _) => Some(*cbit),
        _ => None,
    }
}

fn find_moved(v: &Val) -> Option<(QubitId, SourceLoc)> {
    match v {
        Val::Moved(qubit, at) => Some((*qubit, *at)),
        _ => parts(v).into_iter().find_map(find_moved),
    }
}

/// Replace `qubits` wherever they are held in `slot`.
fn mark_moved(slot: &mut Val, qubits: &HashSet<QubitId>, at: SourceLoc) {
    match slot {
        Val::Qubit(q) if qubits.contains(q) => *slot = Val::Moved(*q, at),
        Val::Array(items) | Val::Tuple(items) => {
            for item in items {
                mark_moved(item, qubits, at);
            }
        }
        Val::Struct(fields) => {
            for (_, item) in fields {
                mark_moved(item, qubits, at);
            }
        }
        _ => {}
    }
}

/// Convert int to float wherever the value being replaced holds a float.
fn widen_like(old: &Val, new: Val) -> Val {
    match (old, new) {
        (Val::Float(_), Val::Int(i)) => Val::Float(i as f64),
        (Val::Tuple(old), Val::Tuple(new)) => Val::Tuple(
            old.iter()
                .zip(new)
                .map(|(old, new)| widen_like(old, new))
                .collect(),
        ),
        (_, new) => new,
    }
}

fn member(base: &Val, field: &str) -> Option<Val> {
    match base {
        Val::Tuple(items) => items.get(field.parse::<usize>().ok()?).cloned(),
        Val::Struct(fields) => fields
            .iter()
            .find(|(n, _)| n == field)
            .map(|(_, v)| v.clone()),
        _ => None,
    }
}

fn describe(v: &Val) -> &'static str {
    match v {
        Val::Int(_) => "an int",
        Val::Float(_) => "a float",
        Val::Bool(_) => "a bool",
        Val::Str(_) => "a string",
        Val::Qubit(_) => "a qubit",
        Val::Moved(..) => "a moved qubit",
        Val::Cbit(_) => "a cbit",
        Val::Array(_) => "an array",
        Val::Tuple(_) => "a tuple",
        Val::Struct(_) => "a struct",
        Val::Test(..) | Val::Runtime => "a run-time value",
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// What code can do that the builder does not run, because a measurement decides how often it runs.
#[derive(Default)]
struct Effects<'a> {
    /// A gate, a measurement or a new qubit, not counting `calls`.
    quantum: bool,
    calls: Vec<&'a str>,
    /// The variables from outside that it assigns.
    assigned: Vec<&'a str>,
    /// Its own variables that are visible here. They can have the same names.
    own: Vec<&'a str>,
    returns: bool,
}

/// Both functions name every kind of statement and expression, so that a new one cannot be
/// forgotten: whatever is missing here disappears from the output without a message.
impl<'a> Effects<'a> {
    fn stmt(&mut self, stmt: &'a Stmt) {
        let outside = self.own.len();
        match stmt {
            Stmt::Let(name, ty, value, _, _) => {
                self.quantum |= matches!(ty, Type::Qreg(_) | Type::Qubit);
                self.expr(value);
                self.own.push(name);
                return;
            }
            Stmt::Assign(name, value, _) => {
                self.assign(name);
                self.expr(value);
            }
            Stmt::Expr(expr, _) => self.expr(expr),
            Stmt::Block(stmts, _) => stmts.iter().for_each(|stmt| self.stmt(stmt)),
            Stmt::If(cond, then_branch, else_branch, _) => {
                self.expr(cond);
                self.stmt(then_branch);
                if let Some(else_branch) = else_branch {
                    self.stmt(else_branch);
                }
            }
            Stmt::While(cond, body, _) => {
                self.expr(cond);
                self.stmt(body);
            }
            Stmt::ForRange(var, start, end, step, body, _)
            | Stmt::QForRange(var, start, end, step, body, _) => {
                self.expr(start);
                self.expr(end);
                if let Some(step) = step {
                    self.expr(step);
                }
                self.own.push(var);
                self.stmt(body);
            }
            Stmt::Return(value, _) => {
                self.returns = true;
                if let Some(value) = value {
                    self.expr(value);
                }
            }
            Stmt::QIf(..) => self.quantum = true,
            Stmt::Break(_) | Stmt::Continue(_) | Stmt::TypeAlias(..) | Stmt::StructDef(..) => {}
        }
        self.own.truncate(outside);
    }

    fn expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::LiteralInt(..)
            | Expr::LiteralFloat(..)
            | Expr::LiteralBool(..)
            | Expr::LiteralString(..)
            | Expr::Variable(..) => {}
            Expr::LiteralQubit(..) => self.quantum = true,
            Expr::BinaryOp(left, op, right, _) => {
                if *op == BinaryOp::Assign || op.compound().is_some() {
                    let mut root = left.as_ref();
                    while let Expr::Index(base, _, _) | Expr::MemberAccess(base, _, _) = root {
                        root = base;
                    }
                    if let Expr::Variable(name, _) = root {
                        self.assign(name);
                    }
                }
                self.expr(left);
                self.expr(right);
            }
            Expr::UnaryOp(_, operand, _) => self.expr(operand),
            Expr::Call(name, args, _) => {
                self.calls.push(name);
                args.iter().for_each(|arg| self.expr(arg));
            }
            Expr::Index(base, index, _) => {
                self.expr(base);
                self.expr(index);
            }
            Expr::MemberAccess(base, _, _) => self.expr(base),
            Expr::Measure(..) | Expr::GateApply(..) => self.quantum = true,
            Expr::Tuple(items, _) => items.iter().for_each(|item| self.expr(item)),
            Expr::StructLiteral(_, fields, _) => {
                fields.iter().for_each(|(_, value)| self.expr(value));
            }
        }
    }

    fn assign(&mut self, name: &'a str) {
        if !self.own.contains(&name) {
            self.assigned.push(name);
        }
    }
}

fn convert_type(ast_type: &Type) -> QirType {
    match ast_type {
        Type::Int => QirType::Int,
        Type::Float => QirType::Float,
        Type::Bool => QirType::Bool,
        Type::String => QirType::String,
        Type::Qubit => QirType::Qubit,
        Type::Cbit => QirType::Cbit,
        Type::Qreg(size) => QirType::Qreg(*size),
        Type::Array(elem_type, size) => QirType::Array(Box::new(convert_type(elem_type)), *size),
        Type::Unit => QirType::Unit,
        Type::Tuple(types) => QirType::Tuple(types.iter().map(convert_type).collect()),
        Type::Named(name) => QirType::Struct(name.clone(), Vec::new()),
        Type::Function(params, ret) => QirType::Function(
            params.iter().map(convert_type).collect(),
            Box::new(convert_type(ret)),
        ),
    }
}
