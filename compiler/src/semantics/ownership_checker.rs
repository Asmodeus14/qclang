// src/semantics/ownership_checker.rs - affine ownership rules for quantum values
//
// Runs after `SemanticAnalyzer` has accepted the program (so every name
// resolves and every expression is well typed) and enforces:
//
// * No cloning: binding a quantum value to a new name (`let b: qubit = a;`),
//   passing it to a function, returning it or storing it in a tuple/struct
//   *moves* it. Any later use of the old name is an error.
// * `inout` lends: an argument for an `inout` parameter is used like the operand
//   of a gate, and nothing moves. In return, the function may not measure or
//   move it, on any path (`give_back`), and no other argument of the same call
//   may hold the same qubits (`check_call`).
// * Measurement consumes: a qubit cannot be used (gate, measure, move) after
//   it has been measured.
// * A single gate application may not name the same qubit twice
//   (`CNOT(q, q)`).
// * Branches: a value consumed on either side of an `if`/`else` is treated as
//   consumed afterwards ("may have been measured"). A side that returns never
//   reaches the code after the branch, so what it consumed does not count there.
//   The right side of `&&` and `||` is such a branch too.
// * Loops: a value declared outside a loop may not be consumed inside it,
//   because it would be consumed again on the next iteration.
// * Gates have a purpose: a function may drop a qubit, but not one whose gates
//   cannot affect anything that is measured or returned. `main` is left out,
//   because its final state can be the result of the program. An `inout`
//   parameter goes back to the caller, so it counts there (`Flow`).
//
// Resources are tracked as *paths*: a variable, optionally followed by
// constant indices (`q[2]`) and field names (`s.target`). An index that is not
// a literal (`q[i]`) cannot be resolved here; such uses are checked exactly
// after loop unrolling by `QirAnalyzer`'s linearity verifier.
use crate::ast::*;
use crate::diagnostic::{Diagnostic, Phase};
use crate::qir::builder::trial::result_is_params;
use crate::semantics::symbols::TypeRegistry;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
enum Seg {
    Index(i64),
    Field(String),
    /// An index that is known after the loops are unrolled. Two of them are only certain to be the
    /// same in one call, with the same text, or if a long one stands at the same place.
    Computed(String, Option<(usize, usize)>),
}

impl Seg {
    fn computed(index: &Expr) -> Self {
        match short_text(index) {
            Some(text) => Seg::Computed(text, None),
            None => {
                let span = index.span();
                Seg::Computed("...".to_string(), Some((span.line, span.column)))
            }
        }
    }
}

#[derive(Debug, Clone)]
struct Path {
    uid: usize,
    name: String,
    segs: Vec<Seg>,
}

impl std::fmt::Display for Path {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)?;
        for seg in &self.segs {
            match seg {
                Seg::Index(i) => write!(f, "[{}]", i)?,
                Seg::Field(field) => write!(f, ".{}", field)?,
                Seg::Computed(text, _) => write!(f, "[{}]", text)?,
            }
        }
        Ok(())
    }
}

impl Path {
    /// Two paths overlap when one is a prefix of the other (`q` and `q[1]`).
    fn overlaps(&self, other: &Path) -> bool {
        self.uid == other.uid && self.segs.iter().zip(other.segs.iter()).all(|(a, b)| a == b)
    }

    fn same(&self, other: &Path) -> bool {
        self.uid == other.uid && self.segs == other.segs
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum How {
    Measured,
    Moved,
}

/// Where a moved value goes.
#[derive(Debug, Clone, PartialEq)]
enum Taker {
    /// Another variable, a tuple or a struct.
    Variable,
    /// The value of a gate inside another expression, as in `CNOT(H(a), b)`.
    Gate,
    Function(String),
    Measurement,
    Return,
}

#[derive(Debug, Clone)]
struct Consumed {
    path: Path,
    how: How,
    taker: Taker,
    span: Span,
    /// Consumed on only one path through a branch.
    maybe: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Action {
    /// Borrowed in place, e.g. as a gate operand.
    Use,
    /// Consumed by measurement.
    Measure,
    /// Ownership transferred to another binding, function or aggregate.
    Move,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Ctx {
    /// The expression's value flows somewhere (let, argument, return...).
    Value,
    /// The expression is evaluated for its effect only (a statement).
    Effect,
}

/// Qubits in an argument of a function that has `inout` parameters.
struct Passed<'a> {
    path: Path,
    place: &'a Expr,
    inout: bool,
}

/// What becomes of a quantum variable. Variables that share a gate, or hold the
/// same qubits, are joined: what happens to one can matter for the others.
#[derive(Debug, Clone)]
struct Life {
    name: String,
    span: Span,
    is_param: bool,
    /// Another variable of the same group, or the variable itself.
    joined: usize,
    /// The last gate, or call of a function that applies gates.
    last_gate: Option<(Span, Change)>,
    /// Measured, returned or given to a function.
    used: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Change {
    Gate,
    Call,
}

/// The quantum variables of one function, and how they meet.
#[derive(Debug, Clone, Default)]
struct Flow {
    lives: HashMap<usize, Life>,
    params: Vec<Option<usize>>,
    /// Calls of functions with `inout` parameters. What they do to their arguments is known when
    /// all functions have been looked at.
    calls: Vec<Lent>,
}

/// A call of a function with `inout` parameters.
#[derive(Debug, Clone)]
struct Lent {
    callee: String,
    span: Span,
    /// The variables in each argument.
    args: Vec<Vec<usize>>,
}

/// What a function does to a quantum parameter.
#[derive(Debug, Clone)]
pub(crate) struct Effect {
    inout: bool,
    /// The same number for parameters that can influence each other.
    group: usize,
    changed: bool,
    /// It can influence a measurement, or something that the function returns.
    used: bool,
}

impl Flow {
    /// The variable that stands for the whole group of `uid`.
    fn group(&self, mut uid: usize) -> usize {
        while self.lives[&uid].joined != uid {
            uid = self.lives[&uid].joined;
        }
        uid
    }

    fn join(&mut self, uids: &[usize]) {
        for pair in uids.windows(2) {
            let (from, to) = (self.group(pair[0]), self.group(pair[1]));
            self.lives.entry(from).and_modify(|life| life.joined = to);
        }
    }

    fn use_up(&mut self, uids: &[usize]) {
        for uid in uids {
            self.lives.entry(*uid).and_modify(|life| life.used = true);
        }
    }

    fn change(&mut self, uids: &[usize], span: &Span, change: Change) {
        for uid in uids {
            self.lives.entry(*uid).and_modify(|life| {
                let place = |span: &Span| (span.line, span.column);
                match &life.last_gate {
                    // Calls are added after the gates of the whole function.
                    Some((last, _)) if place(last) > place(span) => {}
                    _ => life.last_gate = Some((span.clone(), change)),
                }
            });
        }
    }

    /// Treat `call` like the gates inside the function.
    fn apply(&mut self, call: &Lent, effects: &[Option<Effect>]) {
        let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
        for (uids, effect) in call.args.iter().zip(effects) {
            let Some(effect) = effect else { continue };
            let mut others = effects.iter().flatten();
            let comes_back = others.any(|other| other.inout && other.group == effect.group);
            if effect.used || !comes_back {
                self.use_up(uids);
            }
            if effect.changed {
                self.change(uids, &call.span, Change::Call);
            }
            groups.entry(effect.group).or_default().extend(uids);
        }
        for uids in groups.values() {
            self.join(uids);
        }
    }

    fn effects(&self, function: &Function) -> Vec<Option<Effect>> {
        // By group: whether it is changed, and whether it is used.
        let mut groups: HashMap<usize, (bool, bool)> = HashMap::new();
        for (uid, life) in &self.lives {
            let (changed, used) = groups.entry(self.group(*uid)).or_default();
            *changed |= life.last_gate.is_some();
            *used |= life.used;
        }
        let params = function.params.iter().zip(&self.params);
        params
            .map(|(param, uid)| {
                let group = self.group((*uid)?);
                let (changed, used) = groups[&group];
                Some(Effect {
                    inout: param.inout,
                    group,
                    changed,
                    used,
                })
            })
            .collect()
    }
}

pub(crate) type Effects = HashMap<String, Vec<Option<Effect>>>;

/// Gates that cannot affect any result.
#[derive(Debug, Clone)]
struct Unused {
    function: String,
    /// A promise about the parameters of the function can still see them.
    in_params: bool,
    error: Diagnostic,
}

#[derive(Debug, Clone)]
pub struct OwnershipChecker {
    type_registry: TypeRegistry,
    scopes: Vec<HashMap<String, (usize, Type)>>,
    next_uid: usize,
    consumed: Vec<Consumed>,
    /// Every path to the statement being checked has already returned.
    returned: bool,
    /// For each enclosing loop: what was consumed at each `break`/`continue`.
    loop_exits: Vec<Vec<Consumed>>,
    /// Where a value goes that moves now.
    taker: Taker,
    /// Which parameters of each function are `inout`. Functions without one are left out.
    signatures: HashMap<String, Vec<bool>>,
    /// What the functions in `signatures` do to their parameters.
    effects: Effects,
    /// The `inout` parameters of the function being checked.
    lent: HashMap<usize, Param>,
    /// What was consumed at each end of the function.
    ends: Vec<Vec<Consumed>>,
    /// The quantum variables of the function being checked, and of those before it.
    flow: Flow,
    flows: HashMap<String, Flow>,
    unused: Vec<Unused>,
    /// The function being checked, and which functions each one calls.
    function: String,
    calls: HashMap<String, HashSet<String>>,
    errors: Vec<Diagnostic>,
}

impl Default for OwnershipChecker {
    fn default() -> Self {
        Self::new()
    }
}

impl OwnershipChecker {
    pub fn new() -> Self {
        Self {
            type_registry: TypeRegistry::new(),
            scopes: vec![HashMap::new()],
            next_uid: 0,
            consumed: Vec::new(),
            returned: false,
            loop_exits: Vec::new(),
            taker: Taker::Variable,
            signatures: HashMap::new(),
            effects: HashMap::new(),
            lent: HashMap::new(),
            ends: Vec::new(),
            flow: Flow::default(),
            flows: HashMap::new(),
            unused: Vec::new(),
            function: String::new(),
            calls: HashMap::new(),
            errors: Vec::new(),
        }
    }

    pub fn set_type_registry(&mut self, registry: TypeRegistry) {
        self.type_registry = registry;
    }

    /// The functions of other files that the program can call. `effects` comes from
    /// [`OwnershipChecker::effects`] of these files, with the same names as `functions`.
    pub(crate) fn set_externals(&mut self, functions: &[Function], effects: Effects) {
        self.add_signatures(functions);
        self.effects.extend(effects);
    }

    /// What each function with `inout` parameters does to them.
    pub(crate) fn effects(&self) -> &Effects {
        &self.effects
    }

    fn add_signatures(&mut self, functions: &[Function]) {
        for function in functions.iter().filter(|f| f.has_inout()) {
            let params = function.params.iter().map(|p| p.inout).collect();
            self.signatures.insert(function.name.clone(), params);
        }
    }

    pub fn check_program(&mut self, program: &Program) -> Result<(), Vec<Diagnostic>> {
        self.type_registry.add_definitions(program);
        self.add_signatures(&program.functions);

        for function in &program.functions {
            self.check_function(function);
        }
        self.find_unused(program);
        self.report_unused(program);

        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(self.errors.clone())
        }
    }

    fn check_function(&mut self, function: &Function) {
        self.consumed.clear();
        self.lent.clear();
        self.ends.clear();
        self.function = function.name.clone();
        self.returned = false;
        self.scopes.push(HashMap::new());
        for param in &function.params {
            self.declare(&param.name, &param.ty);
            let uid = self.begin_life(&param.name, &param.span, true);
            self.flow.params.push(uid);
            if let Some(uid) = uid.filter(|_| param.inout) {
                self.lent.insert(uid, param.clone());
            }
        }
        for stmt in &function.body {
            self.check_statement(stmt);
        }
        self.end_function();
        self.give_back();
        self.scopes.pop();
        let flow = std::mem::take(&mut self.flow);
        self.flows.insert(function.name.clone(), flow);
    }

    /// One of the places where the function gives its `inout` parameters back.
    fn end_function(&mut self) {
        if !self.returned && !self.lent.is_empty() {
            let mut gone = self.consumed.clone();
            gone.retain(|c| self.lent.contains_key(&c.path.uid));
            self.ends.push(gone);
        }
        self.returned = true;
    }

    /// Every `inout` parameter has to be there at every end of the function.
    fn give_back(&mut self) {
        let mut lost: Vec<&Consumed> = Vec::new();
        for c in self.ends.iter().flatten() {
            if !lost.iter().any(|l| l.path.same(&c.path)) {
                lost.push(c);
            }
        }
        lost.sort_by_key(|c| (c.span.line, c.span.column));
        for c in lost {
            let gone = |end: &Vec<Consumed>| end.iter().any(|e| !e.maybe && e.path.same(&c.path));
            let always = self.ends.iter().all(gone);
            let param = &self.lent[&c.path.uid];
            let register = c.path.segs.is_empty() && self.is_register(&param.ty);
            let what = if register { "register" } else { "qubit" };
            let (name, function) = (&c.path, &self.function);
            let measured = How::Measured == c.how || c.taker == Taker::Measurement;
            let (happens, hint) = match &c.taker {
                _ if measured => (
                    "measured".to_string(),
                    format!("Measure a helper qubit instead, or remove `inout` if '{function}' uses up the {what}"),
                ),
                Taker::Function(callee) => (
                    format!("moved into '{callee}'"),
                    format!("If '{callee}' gives the {what} back, make its parameter `inout` too"),
                ),
                Taker::Gate => (
                    "moved".to_string(),
                    format!("Apply the gate in a statement of its own, and then use '{name}' itself"),
                ),
                Taker::Return => (
                    "returned".to_string(),
                    format!("Leave '{name}' out of the `return`"),
                ),
                _ => ("moved".to_string(), format!("Use '{name}' itself")),
            };
            let consequence = match c.taker {
                Taker::Return if !measured => ", but it goes back to the caller anyway",
                _ if always => ", so the caller cannot get it back",
                _ => " on one path, so the caller cannot get it back",
            };
            let message = format!("`inout` {what} '{name}' is {happens}{consequence}");
            let label = format!("given back when '{function}' ends");
            let detail = format!(" (declared at line {})", param.span.line);
            let error = Diagnostic::error(Phase::Ownership, &c.span, message, hint);
            self.errors.push(error.relate(&param.span, &label, detail));
        }
    }

    fn is_register(&self, ty: &Type) -> bool {
        matches!(self.type_registry.resolve_type(ty), Ok(Type::Qreg(_)))
    }

    /// Follow a variable that was just declared, if it holds qubits.
    fn begin_life(&mut self, name: &str, span: &Span, is_param: bool) -> Option<usize> {
        let (uid, ty) = self.lookup(name)?;
        let uid = *uid;
        if !self.type_registry.is_quantum_type(ty).unwrap_or(false) {
            return None;
        }
        let life = Life {
            name: name.to_string(),
            span: span.clone(),
            is_param,
            joined: uid,
            last_gate: None,
            used: false,
        };
        self.flow.lives.insert(uid, life);
        Some(uid)
    }

    /// Note what an expression does with quantum variables, and return those whose
    /// qubits its value holds. A call counts as a use, whatever the function does,
    /// unless it has `inout` parameters.
    fn follow(&mut self, expr: &Expr) -> Vec<usize> {
        match expr {
            Expr::Variable(name, _) => {
                let uid = self.lookup(name).map(|(uid, _)| *uid);
                uid.filter(|uid| self.flow.lives.contains_key(uid))
                    .into_iter()
                    .collect()
            }
            Expr::Index(base, index, _) => {
                self.follow(index);
                self.follow(base)
            }
            Expr::MemberAccess(base, _, _) => self.follow(base),
            Expr::Measure(arg, _) => {
                let measured = self.follow(arg);
                self.flow.use_up(&measured);
                Vec::new()
            }
            Expr::Call(callee, args, span) => {
                let args: Vec<_> = args.iter().map(|arg| self.follow(arg)).collect();
                if self.signatures.contains_key(callee) {
                    let (callee, span) = (callee.clone(), span.clone());
                    self.flow.calls.push(Lent { callee, span, args });
                } else {
                    self.flow.use_up(&args.concat());
                }
                let caller = self.function.clone();
                self.calls.entry(caller).or_default().insert(callee.clone());
                Vec::new()
            }
            Expr::GateApply(_, args, span) => {
                let operands = self.follow_all(args);
                self.flow.change(&operands, span, Change::Gate);
                self.flow.join(&operands);
                operands
            }
            Expr::Tuple(values, _) => self.follow_all(values),
            Expr::StructLiteral(_, fields, _) => {
                self.follow_all(fields.iter().map(|(_, value)| value))
            }
            Expr::BinaryOp(lhs, _, rhs, _) => self.follow_all([lhs.as_ref(), rhs.as_ref()]),
            Expr::UnaryOp(_, operand, _) => self.follow(operand),
            Expr::LiteralInt(..)
            | Expr::LiteralFloat(..)
            | Expr::LiteralBool(..)
            | Expr::LiteralString(..)
            | Expr::LiteralQubit(..) => Vec::new(),
        }
    }

    fn follow_all<'a>(&mut self, exprs: impl IntoIterator<Item = &'a Expr>) -> Vec<usize> {
        exprs.into_iter().flat_map(|e| self.follow(e)).collect()
    }

    /// Look at every function, after those that it calls.
    fn find_unused(&mut self, program: &Program) {
        let mut unused: HashMap<&str, Vec<Unused>> = HashMap::new();
        for function in self.callees_first(program) {
            let name = function.name.as_str();
            let mut flow = self.flows.remove(name).unwrap_or_default();
            for call in std::mem::take(&mut flow.calls) {
                flow.apply(&call, &self.effects[&call.callee]);
            }
            if function.has_inout() {
                self.effects
                    .insert(function.name.clone(), flow.effects(function));
            }
            let params = function.params.iter().zip(&flow.params);
            let returned = params.filter_map(|(param, uid)| uid.filter(|_| param.inout));
            let returned: Vec<usize> = returned.collect();
            flow.use_up(&returned);
            if name != "main" {
                unused.insert(name, Self::unused_in(name, &flow));
            }
        }
        for function in &program.functions {
            self.unused
                .extend(unused.remove(function.name.as_str()).unwrap_or_default());
        }
    }

    /// The type checker has made sure that no function leads back to itself.
    fn callees_first<'a>(&self, program: &'a Program) -> Vec<&'a Function> {
        let functions = program.functions.iter();
        let by_name: HashMap<&str, &Function> = functions.map(|f| (f.name.as_str(), f)).collect();
        let mut order = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        for function in &program.functions {
            // `true` once everything that the function calls is in `order`.
            let mut todo = vec![(function, false)];
            while let Some((function, ready)) = todo.pop() {
                if ready {
                    order.push(function);
                } else if seen.insert(&function.name) {
                    todo.push((function, true));
                    let callees = self.calls.get(&function.name).into_iter().flatten();
                    let callees = callees.filter_map(|name| by_name.get(name.as_str()));
                    todo.extend(callees.map(|callee| (*callee, false)));
                }
            }
        }
        order
    }

    /// The groups of a function that have a gate and were never used.
    fn unused_in(function: &str, flow: &Flow) -> Vec<Unused> {
        let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
        for uid in flow.lives.keys() {
            groups.entry(flow.group(*uid)).or_default().push(*uid);
        }
        let mut found = Vec::new();
        for mut group in groups.into_values() {
            group.sort_unstable();
            let lives: Vec<&Life> = group.iter().map(|uid| &flow.lives[uid]).collect();
            if lives.iter().any(|life| life.used) {
                continue;
            }
            let first = lives.iter().find_map(|l| Some((l, l.last_gate.as_ref()?)));
            let Some((life, (gate, change))) = first else {
                continue;
            };
            let error = Diagnostic::error(
                Phase::Ownership,
                &life.span,
                format!(
                    "Qubit '{}' is dropped, so its gates have no effect",
                    life.name
                ),
                "Measure it, return it, or remove its gates",
            );
            let last = match change {
                Change::Gate => "last gate",
                Change::Call => "last changed",
            };
            let detail = format!(" ({} at line {})", last, gate.line);
            found.push((
                group[0],
                Unused {
                    function: function.to_string(),
                    in_params: lives.iter().any(|life| life.is_param),
                    error: error.relate(gate, &format!("{} here", last), detail),
                },
            ));
        }
        found.sort_by_key(|(uid, _)| *uid);
        found.into_iter().map(|(_, unused)| unused).collect()
    }

    /// Report gates without effect, except on parameters that a promise looks at:
    /// its own function returns no qubit or bit, or calls the function with the gates.
    fn report_unused(&mut self, program: &Program) {
        let mut compared: HashSet<&str> = HashSet::new();
        for function in &program.functions {
            for promise in &function.promises {
                compared.insert(&function.name);
                if let Expect::SameAs(other, _) = &promise.expect {
                    compared.insert(other);
                }
            }
        }
        let functions = program.functions.iter();
        let mut watched: Vec<&str> = functions
            .filter(|f| compared.contains(f.name.as_str()))
            .filter(|f| result_is_params(f, &self.type_registry))
            .map(|f| f.name.as_str())
            .collect();
        let mut next = 0;
        while next < watched.len() {
            for callee in self.calls.get(watched[next]).into_iter().flatten() {
                if !watched.contains(&callee.as_str()) {
                    watched.push(callee);
                }
            }
            next += 1;
        }
        for unused in &self.unused {
            if !(unused.in_params && watched.contains(&unused.function.as_str())) {
                self.errors.push(unused.error.clone());
            }
        }
    }

    /// Check an expression, and return the quantum variables whose qubits its value holds.
    fn evaluate(&mut self, expr: &Expr, ctx: Ctx) -> Vec<usize> {
        self.check_expr(expr, ctx);
        self.follow(expr)
    }

    fn declare(&mut self, name: &str, ty: &Type) {
        let resolved = self
            .type_registry
            .resolve_type(ty)
            .unwrap_or_else(|_| ty.clone());
        let uid = self.next_uid;
        self.next_uid += 1;
        self.scopes
            .last_mut()
            .expect("scope stack is never empty")
            .insert(name.to_string(), (uid, resolved));
    }

    fn lookup(&self, name: &str) -> Option<&(usize, Type)> {
        self.scopes.iter().rev().find_map(|scope| scope.get(name))
    }

    fn scoped(&mut self, stmt: &Stmt) {
        self.scopes.push(HashMap::new());
        self.check_statement(stmt);
        self.scopes.pop();
    }

    fn check_statement(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let(name, ty, expr, _, span) => {
                let mut held = self.evaluate(expr, Ctx::Value);
                self.declare(name, ty);
                held.extend(self.begin_life(name, span, false));
                self.flow.join(&held);
            }
            Stmt::Assign(_, expr, _) => {
                self.evaluate(expr, Ctx::Value);
            }
            Stmt::Expr(expr, _) => {
                self.evaluate(expr, Ctx::Effect);
            }
            Stmt::Return(expr, _) => {
                if let Some(expr) = expr {
                    self.taker = Taker::Return;
                    let returned = self.evaluate(expr, Ctx::Value);
                    self.taker = Taker::Variable;
                    self.flow.use_up(&returned);
                }
                self.end_function();
            }
            Stmt::Block(stmts, _) => {
                self.scopes.push(HashMap::new());
                for stmt in stmts {
                    self.check_statement(stmt);
                }
                self.scopes.pop();
            }
            Stmt::If(cond, then_branch, else_branch, _) => {
                self.evaluate(cond, Ctx::Value);
                self.check_branches(then_branch, else_branch.as_deref());
            }
            Stmt::QIf(cond, then_branch, else_branch, _) => {
                self.evaluate(cond, Ctx::Effect);
                self.check_branches(then_branch, else_branch.as_deref());
            }
            Stmt::While(cond, body, _) => {
                self.evaluate(cond, Ctx::Value);
                self.check_loop_body(body, None);
            }
            Stmt::ForRange(var, start, end, step, body, _)
            | Stmt::QForRange(var, start, end, step, body, _) => {
                self.evaluate(start, Ctx::Value);
                self.evaluate(end, Ctx::Value);
                if let Some(step) = step {
                    self.evaluate(step, Ctx::Value);
                }
                self.check_loop_body(body, Some(var));
            }
            Stmt::Break(_) | Stmt::Continue(_) => {
                if let Some(exits) = self.loop_exits.last_mut() {
                    exits.extend(self.consumed.iter().cloned());
                }
            }
            Stmt::TypeAlias(..) | Stmt::StructDef(..) => {}
        }
    }

    /// Check both arms from the same starting state, then join: anything
    /// consumed on either path counts as consumed afterwards. An arm that
    /// returns does not reach the code afterwards, so only the other arm counts.
    fn check_branches(&mut self, then_branch: &Stmt, else_branch: Option<&Stmt>) {
        let before = self.consumed.clone();
        let unreachable = std::mem::replace(&mut self.returned, false);

        self.scoped(then_branch);
        let after_then = std::mem::replace(&mut self.consumed, before.clone());
        let then_returned = std::mem::replace(&mut self.returned, false);

        if let Some(else_branch) = else_branch {
            self.scoped(else_branch);
        }
        let after_else = std::mem::replace(&mut self.consumed, before.clone());
        let else_returned = std::mem::replace(&mut self.returned, unreachable);

        match (then_returned, else_returned) {
            (true, false) => {
                self.consumed = after_else;
                return;
            }
            (false, true) => {
                self.consumed = after_then;
                return;
            }
            (true, true) => self.returned = true,
            (false, false) => {}
        }

        let new_in = |list: &[Consumed]| -> Vec<Consumed> {
            list.iter()
                .filter(|c| !before.iter().any(|b| b.path.same(&c.path)))
                .cloned()
                .collect()
        };
        let then_new = new_in(&after_then);
        let else_new = new_in(&after_else);

        let mut joined = before.clone();
        for c in &then_new {
            let in_both = else_new.iter().any(|e| e.path.same(&c.path));
            joined.push(Consumed {
                maybe: c.maybe || !in_both,
                ..c.clone()
            });
        }
        for c in &else_new {
            if !then_new.iter().any(|t| t.path.same(&c.path)) {
                joined.push(Consumed {
                    maybe: true,
                    ..c.clone()
                });
            }
        }
        self.consumed = joined;
    }

    fn check_loop_body(&mut self, body: &Stmt, loop_var: Option<&String>) {
        let outer_uid_limit = self.next_uid;
        let before = self.consumed.clone();
        let unreachable = std::mem::replace(&mut self.returned, false);
        self.loop_exits.push(Vec::new());

        self.scopes.push(HashMap::new());
        if let Some(var) = loop_var {
            self.declare(var, &Type::Int);
        }
        self.check_statement(body);
        self.scopes.pop();

        // The paths that go on to another iteration or leave the loop: the end
        // of the body, `break` and `continue`, but not `return`.
        let mut reached = self.loop_exits.pop().unwrap_or_default();
        if std::mem::replace(&mut self.returned, unreachable) {
            self.consumed = before.clone();
        } else {
            reached.splice(0..0, self.consumed.iter().cloned());
        }

        let mut offenders: Vec<Consumed> = Vec::new();
        for c in reached {
            // `give_back` reports what an `inout` parameter loses.
            if c.path.uid < outer_uid_limit
                && !self.lent.contains_key(&c.path.uid)
                && !before.iter().any(|b| b.path.same(&c.path))
                && !offenders.iter().any(|o| o.path.same(&c.path))
            {
                offenders.push(c);
            }
        }
        for c in offenders {
            self.errors.push(Diagnostic::error(
                Phase::Ownership,
                &c.span,
                format!(
                    "Quantum value '{}' is {} inside a loop but declared outside it; it would be consumed again on the next iteration",
                    c.path,
                    if c.how == How::Measured { "measured" } else { "moved" }
                ),
                "Declare the qubit inside the loop, or index a register with the loop variable (e.g. measure(q[i]))",
            ));
        }
    }

    /// Resolve an lvalue-like expression to a resource path.
    fn full_path(&self, expr: &Expr) -> Option<Path> {
        let (base, seg) = match expr {
            Expr::Variable(name, _) => {
                let (uid, _) = self.lookup(name)?;
                return Some(Path {
                    uid: *uid,
                    name: name.clone(),
                    segs: Vec::new(),
                });
            }
            Expr::Index(base, index, _) => match index.as_ref() {
                Expr::LiteralInt(i, _) => (base, Seg::Index(*i)),
                index => (base, Seg::computed(index)),
            },
            Expr::MemberAccess(base, field, _) => (base, Seg::Field(field.clone())),
            _ => return None,
        };
        let mut path = self.full_path(base)?;
        path.segs.push(seg);
        Some(path)
    }

    /// The path up to the first index that is not a literal, and whether there is none.
    fn path_of(&self, expr: &Expr) -> Option<(Path, bool)> {
        let mut path = self.full_path(expr)?;
        let mut segs = path.segs.iter();
        match segs.position(|seg| matches!(seg, Seg::Computed(..))) {
            Some(known) => {
                path.segs.truncate(known);
                Some((path, false))
            }
            None => Some((path, true)),
        }
    }

    /// Static type of a path-like expression, if it is one.
    fn expr_type(&self, expr: &Expr) -> Option<Type> {
        let ty = match expr {
            Expr::Variable(name, _) => self.lookup(name)?.1.clone(),
            Expr::Index(base, _, _) => match self.expr_type(base)? {
                Type::Qreg(_) => Type::Qubit,
                Type::Array(elem, _) => *elem,
                _ => return None,
            },
            Expr::MemberAccess(base, field, _) => match self.expr_type(base)? {
                Type::Named(name) => {
                    let def = self.type_registry.get_struct_def(&name)?;
                    def.fields.iter().find(|f| &f.name == field)?.ty.clone()
                }
                Type::Tuple(types) => types.get(field.parse::<usize>().ok()?)?.clone(),
                _ => return None,
            },
            _ => return None,
        };
        self.type_registry.resolve_type(&ty).ok()
    }

    fn is_quantum(&self, expr: &Expr) -> bool {
        self.expr_type(expr)
            .map(|t| self.type_registry.is_quantum_type(&t).unwrap_or(false))
            .unwrap_or(false)
    }

    /// Record a use/consumption of a quantum path, reporting conflicts.
    fn touch(&mut self, expr: &Expr, action: Action) {
        let Some((path, precise)) = self.path_of(expr) else {
            return;
        };

        let conflict = self
            .consumed
            .iter()
            .find(|c| {
                if precise {
                    c.path.overlaps(&path)
                } else {
                    // `q[i]`: only a consumption of `q` itself (or a prefix of
                    // it) is a definite conflict.
                    c.path.uid == path.uid && c.path.segs.len() <= path.segs.len()
                }
            })
            .cloned();

        if let Some(c) = conflict {
            let line = c.span.line;
            let (message, detail, label, hint) = match (c.how, c.maybe) {
                (How::Measured, false) if action == Action::Measure => (
                    format!("Qubit '{}' is measured twice", path),
                    format!(" (already measured at line {})", line),
                    "first measured here",
                    "Measurement consumes a qubit; use the first result again instead",
                ),
                (How::Measured, false) => (
                    format!("Qubit '{}' used after measurement", path),
                    format!(" (measured at line {})", line),
                    "measured here",
                    "Measurement consumes the qubit. Do this before measuring, or use a new qubit",
                ),
                (How::Measured, true) => (
                    format!("Qubit '{}' may have been measured", path),
                    format!(" (in a branch at line {})", line),
                    "measured here, on only one path",
                    "Measure the qubit on every path, or only after the branch",
                ),
                (How::Moved, maybe) => (
                    format!("Use of moved quantum value '{}'", path),
                    format!(
                        " ({}moved at line {})",
                        if maybe { "possibly " } else { "" },
                        line
                    ),
                    if maybe {
                        "moved here, on only one path"
                    } else {
                        "moved here"
                    },
                    "Quantum values cannot be copied (no-cloning); use the new binding instead",
                ),
            };
            let error = Diagnostic::error(Phase::Ownership, expr.span(), message, hint);
            self.errors.push(error.relate(&c.span, label, detail));
            return;
        }

        let how = match action {
            Action::Use => return,
            Action::Measure => How::Measured,
            Action::Move => How::Moved,
        };
        // Which element of an `inout` register it is does not matter: none may be missing.
        let path = match self.full_path(expr) {
            Some(full) if self.lent.contains_key(&path.uid) => full,
            _ if precise => path,
            _ => return,
        };
        self.consumed.push(Consumed {
            path,
            how,
            taker: self.taker.clone(),
            span: expr.span().clone(),
            maybe: false,
        });
    }

    /// Check an expression whose value goes to `taker`.
    fn hand_over(&mut self, expr: &Expr, taker: Taker) {
        let outer = std::mem::replace(&mut self.taker, taker);
        self.check_expr(expr, Ctx::Value);
        self.taker = outer;
    }

    /// Check a call. No other argument may hold the qubits of an `inout` argument, and they may
    /// not be measured or moved before the function has ended.
    fn check_call(&mut self, name: &str, args: &[Expr]) {
        let taker = Taker::Function(name.to_string());
        let Some(signature) = self.signatures.get(name).cloned() else {
            for arg in args {
                self.hand_over(arg, taker.clone());
            }
            return;
        };
        let mut passed: Vec<Passed> = Vec::new();
        for (arg, inout) in args.iter().zip(signature) {
            let held = self.held(arg, inout);
            let twice = held.iter().find_map(|new| {
                let clash =
                    |old: &&Passed| (old.inout || new.inout) && old.path.overlaps(&new.path);
                Some((passed.iter().find(clash)?, new))
            });
            let before = self.consumed.len();
            if !inout {
                self.hand_over(arg, taker.clone());
            } else if twice.is_none() {
                self.touch(arg, Action::Use);
            }
            match twice {
                Some((first, second)) => {
                    let error = self.passed_twice(name, first, second);
                    self.errors.push(error);
                }
                None => self.check_in_use(name, &passed, before),
            }
            passed.extend(held);
        }
    }

    /// The places whose qubits the value of an argument holds.
    fn held<'a>(&self, arg: &'a Expr, inout: bool) -> Vec<Passed<'a>> {
        let mut found = Vec::new();
        let mut todo = vec![arg];
        while let Some(expr) = todo.pop() {
            match expr {
                Expr::GateApply(_, args, _) => todo.extend(args.first()),
                Expr::Tuple(values, _) => todo.extend(values.iter().rev()),
                Expr::StructLiteral(_, fields, _) => {
                    todo.extend(fields.iter().rev().map(|(_, value)| value));
                }
                place if self.is_quantum(place) => {
                    let path = self.full_path(place);
                    found.extend(path.map(|path| Passed { path, place, inout }));
                }
                _ => {}
            }
        }
        found
    }

    /// `foo(q[0], q)`, where one of the two parameters is `inout`.
    fn passed_twice(&self, name: &str, first: &Passed, second: &Passed) -> Diagnostic {
        let (inner, outer) = if second.path.segs.len() < first.path.segs.len() {
            (first, second)
        } else {
            (second, first)
        };
        let kind = |passed: &Passed| match self.expr_type(passed.place) {
            Some(Type::Qubit) => "qubit ",
            Some(Type::Qreg(_)) => "register ",
            _ => "",
        };
        let mut message = format!(
            "{}'{}' is passed more than once to function '{}'",
            kind(inner),
            inner.path,
            name
        );
        message[..1].make_ascii_uppercase();
        let mut hint = "An `inout` argument needs qubits of its own".to_string();
        if inner.path.segs.len() > outer.path.segs.len() {
            let the = if kind(outer).is_empty() { "" } else { "the " };
            let kind = kind(outer);
            hint += &format!(
                ", and {the}{kind}'{}' contains '{}'",
                outer.path, inner.path
            );
        }
        let error = Diagnostic::error(Phase::Ownership, second.place.span(), message, hint);
        let first = first.place.span();
        let detail = format!(" (first passed at line {})", first.line);
        error.relate(first, "first passed here", detail)
    }

    /// `foo(a, measure(a))`: whether an argument has consumed an `inout` argument before it. Its
    /// own entries in `consumed` start at `new`.
    fn check_in_use(&mut self, name: &str, passed: &[Passed], new: usize) {
        for c in &self.consumed[new..] {
            let lent = |p: &&Passed| p.inout && p.path.overlaps(&c.path);
            let Some(argument) = passed.iter().find(lent) else {
                continue;
            };
            let how = match &c.taker {
                _ if c.how == How::Measured => "measured".to_string(),
                Taker::Measurement => "measured".to_string(),
                Taker::Function(other) => format!("moved into '{other}'"),
                _ => "moved".to_string(),
            };
            let error = Diagnostic::error(
                Phase::Ownership,
                &c.span,
                format!("Qubit '{}' is {how} while function '{name}' uses it", c.path),
                "An `inout` argument is in use during the whole call. Do this before or after the call",
            );
            let place = argument.place.span();
            let detail = format!(" (passed to '{name}' at line {})", place.line);
            self.errors
                .push(error.relate(place, &format!("passed to '{name}' here"), detail));
        }
    }

    fn check_expr(&mut self, expr: &Expr, ctx: Ctx) {
        match expr {
            Expr::Variable(..) | Expr::Index(..) | Expr::MemberAccess(..) => {
                if self.is_quantum(expr) {
                    let action = if ctx == Ctx::Value {
                        Action::Move
                    } else {
                        Action::Use
                    };
                    self.touch(expr, action);
                }
            }

            Expr::Measure(arg, _) => {
                if self.is_quantum(arg) {
                    self.touch(arg, Action::Measure);
                } else {
                    self.hand_over(arg, Taker::Measurement);
                }
            }

            Expr::GateApply(gate, args, _) => {
                let mut operands: Vec<(Path, &Span)> = Vec::new();
                for arg in args {
                    if self.is_quantum(arg) {
                        self.touch(arg, Action::Use);
                        if let Some((path, true)) = self.path_of(arg) {
                            if let Some((prev, place)) =
                                operands.iter().find(|(p, _)| p.overlaps(&path))
                            {
                                let message = format!(
                                    "Qubit '{}' is passed more than once to gate {}",
                                    path,
                                    crate::semantics::analyzer::gate_name(gate),
                                );
                                let hint = "A multi-qubit gate needs distinct qubits";
                                let error =
                                    Diagnostic::error(Phase::Ownership, arg.span(), message, hint);
                                let detail = format!(" (overlaps '{}')", prev);
                                self.errors
                                    .push(error.relate(place, "first used here", detail));
                            }
                            operands.push((path, arg.span()));
                        }
                    } else {
                        self.hand_over(arg, Taker::Gate);
                    }
                }
                // `let b: qubit = H(a);` — the gate acts in place and its value
                // is the first operand, which moves into the new binding.
                if ctx == Ctx::Value {
                    if let Some(first) = args.first() {
                        if self.is_quantum(first) {
                            self.touch(first, Action::Move);
                        }
                    }
                }
            }

            Expr::BinaryOp(lhs, BinaryOp::AndAnd | BinaryOp::OrOr, rhs, _) => {
                self.check_expr(lhs, Ctx::Value);
                let before = self.consumed.len();
                self.check_expr(rhs, Ctx::Value);
                // The right side can be skipped, like the body of an `if`.
                for consumed in &mut self.consumed[before..] {
                    consumed.maybe = true;
                }
            }

            Expr::BinaryOp(lhs, op, rhs, _) => {
                if !matches!(
                    op,
                    BinaryOp::Assign
                        | BinaryOp::AddAssign
                        | BinaryOp::SubAssign
                        | BinaryOp::MulAssign
                        | BinaryOp::DivAssign
                ) {
                    self.check_expr(lhs, Ctx::Value);
                }
                self.check_expr(rhs, Ctx::Value);
            }

            Expr::UnaryOp(_, operand, _) => self.check_expr(operand, Ctx::Value),

            Expr::Call(name, args, _) => self.check_call(name, args),

            Expr::Tuple(args, _) => {
                for arg in args {
                    self.check_expr(arg, Ctx::Value);
                }
            }

            Expr::StructLiteral(_, fields, _) => {
                for (_, value) in fields {
                    self.check_expr(value, Ctx::Value);
                }
            }

            Expr::LiteralInt(..)
            | Expr::LiteralFloat(..)
            | Expr::LiteralBool(..)
            | Expr::LiteralString(..)
            | Expr::LiteralQubit(..) => {}
        }
    }
}

/// The text of an index such as `i` or `i + 1`, for messages.
fn short_text(expr: &Expr) -> Option<String> {
    let atom = |expr: &Expr| match expr {
        Expr::Variable(name, _) => Some(name.clone()),
        Expr::LiteralInt(i, _) => Some(i.to_string()),
        _ => None,
    };
    match expr {
        Expr::BinaryOp(
            lhs,
            op @ (BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div),
            rhs,
            _,
        ) => Some(format!("{} {} {}", atom(lhs)?, op, atom(rhs)?)),
        _ => atom(expr),
    }
}
