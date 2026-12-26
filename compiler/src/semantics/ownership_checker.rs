// src/semantics/ownership_checker.rs - affine ownership rules for quantum values
//
// Runs after `SemanticAnalyzer` has accepted the program (so every name
// resolves and every expression is well typed) and enforces:
//
// * No cloning: binding a quantum value to a new name (`let b: qubit = a;`),
//   passing it to a function, returning it or storing it in a tuple/struct
//   *moves* it. Any later use of the old name is an error.
// * Measurement consumes: a qubit cannot be used (gate, measure, move) after
//   it has been measured.
// * A single gate application may not name the same qubit twice
//   (`CNOT(q, q)`).
// * Branches: a value consumed on either side of an `if`/`else` is treated as
//   consumed afterwards ("may have been measured"). A side that returns never
//   reaches the code after the branch, so what it consumed does not count there.
// * Loops: a value declared outside a loop may not be consumed inside it,
//   because it would be consumed again on the next iteration.
// * Gates have a purpose: a function may drop a qubit, but not one whose gates
//   cannot affect anything that is measured or returned. `main` is left out,
//   because its final state can be the result of the program.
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
}

#[derive(Debug, Clone)]
struct Path {
    uid: usize,
    segs: Vec<Seg>,
    display: String,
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

#[derive(Debug, Clone)]
struct Consumed {
    path: Path,
    how: How,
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

/// What becomes of a quantum variable. Variables that share a gate, or hold the
/// same qubits, are joined: what happens to one can matter for the others.
#[derive(Debug, Clone)]
struct Life {
    name: String,
    span: Span,
    is_param: bool,
    /// Another variable of the same group, or the variable itself.
    joined: usize,
    last_gate: Option<Span>,
    /// Measured, returned or given to a function.
    used: bool,
}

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
    /// The quantum variables of the function being checked.
    lives: HashMap<usize, Life>,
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
            lives: HashMap::new(),
            unused: Vec::new(),
            function: String::new(),
            calls: HashMap::new(),
            errors: Vec::new(),
        }
    }

    pub fn set_type_registry(&mut self, registry: TypeRegistry) {
        self.type_registry = registry;
    }

    pub fn check_program(&mut self, program: &Program) -> Result<(), Vec<Diagnostic>> {
        for type_alias in &program.type_aliases {
            self.type_registry
                .add_type_alias(type_alias.name.clone(), type_alias.target.clone());
        }
        for struct_def in &program.struct_defs {
            self.type_registry.add_struct_def(struct_def.clone());
        }

        for function in &program.functions {
            self.check_function(function);
        }
        self.report_unused(program);

        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(self.errors.clone())
        }
    }

    fn check_function(&mut self, function: &Function) {
        self.consumed.clear();
        self.lives.clear();
        self.function = function.name.clone();
        self.returned = false;
        self.scopes.push(HashMap::new());
        for param in &function.params {
            self.declare(&param.name, &param.ty);
            self.begin_life(&param.name, &param.span, true);
        }
        for stmt in &function.body {
            self.check_statement(stmt);
        }
        self.scopes.pop();
        if function.name != "main" {
            self.find_unused();
        }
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
        self.lives.insert(uid, life);
        Some(uid)
    }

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

    /// Note what an expression does with quantum variables, and return those whose
    /// qubits its value holds. A call counts as a use, whatever the function does.
    fn follow(&mut self, expr: &Expr) -> Vec<usize> {
        match expr {
            Expr::Variable(name, _) => {
                let uid = self.lookup(name).map(|(uid, _)| *uid);
                uid.filter(|uid| self.lives.contains_key(uid))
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
                self.use_up(&measured);
                Vec::new()
            }
            Expr::Call(callee, args, _) => {
                let given = self.follow_all(args);
                self.use_up(&given);
                let caller = self.function.clone();
                self.calls.entry(caller).or_default().insert(callee.clone());
                Vec::new()
            }
            Expr::GateApply(_, args, span) => {
                let operands = self.follow_all(args);
                for uid in &operands {
                    self.lives
                        .entry(*uid)
                        .and_modify(|life| life.last_gate = Some(span.clone()));
                }
                self.join(&operands);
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

    /// The groups of the finished function that have a gate and were never used.
    fn find_unused(&mut self) {
        let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
        for uid in self.lives.keys() {
            groups.entry(self.group(*uid)).or_default().push(*uid);
        }
        let mut found = Vec::new();
        for mut group in groups.into_values() {
            group.sort_unstable();
            let lives: Vec<&Life> = group.iter().map(|uid| &self.lives[uid]).collect();
            if lives.iter().any(|life| life.used) {
                continue;
            }
            let first = lives.iter().find_map(|l| Some((l, l.last_gate.as_ref()?)));
            let Some((life, gate)) = first else {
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
            let detail = format!(" (last gate at line {})", gate.line);
            found.push((
                group[0],
                Unused {
                    function: self.function.clone(),
                    in_params: lives.iter().any(|life| life.is_param),
                    error: error.relate(gate, "last gate here", detail),
                },
            ));
        }
        found.sort_by_key(|(uid, _)| *uid);
        self.unused
            .extend(found.into_iter().map(|(_, unused)| unused));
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
                self.join(&held);
            }
            Stmt::Assign(_, expr, _) => {
                self.evaluate(expr, Ctx::Value);
            }
            Stmt::Expr(expr, _) => {
                self.evaluate(expr, Ctx::Effect);
            }
            Stmt::Return(expr, _) => {
                if let Some(expr) = expr {
                    let returned = self.evaluate(expr, Ctx::Value);
                    self.use_up(&returned);
                }
                self.returned = true;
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
            if c.path.uid < outer_uid_limit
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
                    c.path.display,
                    if c.how == How::Measured { "measured" } else { "moved" }
                ),
                "Declare the qubit inside the loop, or index a register with the loop variable (e.g. measure(q[i]))",
            ));
        }
    }

    /// Resolve an lvalue-like expression to a resource path. Returns the path
    /// and whether it is *precise* (every index is a literal).
    fn path_of(&self, expr: &Expr) -> Option<(Path, bool)> {
        match expr {
            Expr::Variable(name, _) => {
                let (uid, _) = self.lookup(name)?;
                Some((
                    Path {
                        uid: *uid,
                        segs: Vec::new(),
                        display: name.clone(),
                    },
                    true,
                ))
            }
            Expr::Index(base, index, _) => {
                let (mut path, precise) = self.path_of(base)?;
                if !precise {
                    return Some((path, false));
                }
                match index.as_ref() {
                    Expr::LiteralInt(i, _) => {
                        path.segs.push(Seg::Index(*i));
                        path.display = format!("{}[{}]", path.display, i);
                        Some((path, true))
                    }
                    _ => Some((path, false)),
                }
            }
            Expr::MemberAccess(base, field, _) => {
                let (mut path, precise) = self.path_of(base)?;
                if !precise {
                    return Some((path, false));
                }
                path.segs.push(Seg::Field(field.clone()));
                path.display = format!("{}.{}", path.display, field);
                Some((path, true))
            }
            _ => None,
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
                    format!("Qubit '{}' is measured twice", path.display),
                    format!(" (already measured at line {})", line),
                    "first measured here",
                    "Measurement consumes a qubit; use the first result again instead",
                ),
                (How::Measured, false) => (
                    format!("Qubit '{}' used after measurement", path.display),
                    format!(" (measured at line {})", line),
                    "measured here",
                    "Measurement consumes the qubit. Do this before measuring, or use a new qubit",
                ),
                (How::Measured, true) => (
                    format!("Qubit '{}' may have been measured", path.display),
                    format!(" (in a branch at line {})", line),
                    "measured here, on only one path",
                    "Measure the qubit on every path, or only after the branch",
                ),
                (How::Moved, maybe) => (
                    format!("Use of moved quantum value '{}'", path.display),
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
        if precise {
            self.consumed.push(Consumed {
                path,
                how,
                span: expr.span().clone(),
                maybe: false,
            });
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
                    self.check_expr(arg, Ctx::Value);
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
                                    path.display,
                                    crate::semantics::analyzer::gate_name(gate),
                                );
                                let hint = "A multi-qubit gate needs distinct qubits";
                                let error =
                                    Diagnostic::error(Phase::Ownership, arg.span(), message, hint);
                                let detail = format!(" (overlaps '{}')", prev.display);
                                self.errors
                                    .push(error.relate(place, "first used here", detail));
                            }
                            operands.push((path, arg.span()));
                        }
                    } else {
                        self.check_expr(arg, Ctx::Value);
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

            Expr::Call(_, args, _) | Expr::Tuple(args, _) => {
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
