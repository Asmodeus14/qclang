// src/qir/builder.rs - lowers a checked AST to QCLang's internal IR
//
// The OpenQASM 2.0 target is a flat circuit, so the builder *evaluates* all
// classical computation at compile time while it walks `main`:
//
// * int/float/bool expressions are folded to constants;
// * `for`/`qfor` loops and `while` loops with compile-time conditions are
//   unrolled (with an iteration budget);
// * `if` with a compile-time condition lowers only the branch that is taken.
//
// Anything the target cannot represent faithfully is a hard error rather than
// a silently different circuit: run-time-conditioned quantum operations, calls
// to user functions (no inlining yet), `qif`, or operands that do not resolve
// to concrete qubits. Classical-only code that depends on measurement results
// (e.g. comparing two cbits to compute a return value) is accepted with a
// warning, because it has no effect on the emitted circuit.
use super::*;
use crate::ast::{BinaryOp, Expr, Function, Gate as AstGate, Program, Stmt, Type, UnaryOp};
use std::collections::HashMap;

/// Upper bound on the total number of loop iterations unrolled per program.
pub const MAX_UNROLLED_ITERATIONS: usize = 100_000;

/// A compile-time value of a QCLang expression.
#[derive(Debug, Clone, PartialEq)]
enum Val {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Qubit(QubitId),
    /// A classical bit slot. Its contents are only known at run time.
    Cbit(CbitId),
    Array(Vec<Val>),
    Tuple(Vec<Val>),
    Struct(Vec<(String, Val)>),
    /// A classical value that depends on run-time data (measurement results).
    Runtime,
}

/// How control leaves a statement.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Flow {
    Normal,
    Break,
    Continue,
    Return,
}

/// Error marker; the message has already been pushed to `errors`.
struct Failed;

type Lower<T> = Result<T, Failed>;

pub struct QirBuilder {
    module: QirModule,
    scopes: Vec<HashMap<String, Val>>,
    errors: Vec<String>,
    warnings: Vec<String>,
    iterations: usize,
    /// Set once control flow after this point depends on a run-time value
    /// (e.g. a `return` inside a measurement-dependent `if`). Quantum
    /// operations after that point cannot be emitted unconditionally.
    divergence: Option<String>,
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
            divergence: None,
            loc: SourceLoc::new(0, 0),
        }
    }

    /// Warnings produced by the last call to [`build_from_program`].
    ///
    /// [`build_from_program`]: QirBuilder::build_from_program
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Lower `main` to a QIR module. Other functions are type-checked by the
    /// semantic passes but are not emitted; calling them from `main` is
    /// reported as unsupported.
    pub fn build_from_program(&mut self, program: &Program) -> Result<QirModule, Vec<String>> {
        let Some(main) = program.functions.iter().find(|f| f.name == "main") else {
            return Err(vec![
                "Lowering error: no `main` function found: the OpenQASM backend compiles the circuit described by `fn main()`".to_string(),
            ]);
        };
        if !main.params.is_empty() {
            return Err(vec![
                "Lowering error: `main` must not take parameters".to_string()
            ]);
        }

        let func = self.build_function(main);
        if !self.errors.is_empty() {
            return Err(std::mem::take(&mut self.errors));
        }
        self.module.add_function(func);
        Ok(self.module.clone())
    }

    fn build_function(&mut self, ast_func: &Function) -> QirFunction {
        let return_type = convert_type(&ast_func.return_type);
        let mut func = QirFunction::new(&ast_func.name, Vec::new(), return_type);

        self.scopes = vec![HashMap::new()];
        for stmt in &ast_func.body {
            match self.lower_stmt(stmt, &mut func) {
                Ok(Flow::Normal) => {}
                Ok(_) | Err(Failed) => break,
            }
        }
        func.add_op(QirOp::Return { value: None });
        func
    }

    // ----------------------------------------------------------------- errors

    fn fail<T>(&mut self, line: usize, message: impl Into<String>) -> Lower<T> {
        let message = message.into();
        if line > 0 {
            self.errors
                .push(format!("Lowering error at line {}: {}", line, message));
        } else {
            self.errors.push(format!("Lowering error: {}", message));
        }
        Err(Failed)
    }

    fn warn(&mut self, line: usize, message: impl Into<String>) {
        let w = format!("line {}: {}", line, message.into());
        if !self.warnings.contains(&w) {
            self.warnings.push(w);
        }
    }

    /// Guard every quantum operation against run-time-dependent control flow.
    fn check_unconditional(&mut self, line: usize) -> Lower<()> {
        if let Some(reason) = self.divergence.clone() {
            return self.fail(
                line,
                format!(
                    "Quantum operation after {}: the OpenQASM 2.0 backend cannot condition quantum operations on run-time values yet",
                    reason
                ),
            );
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

    fn lower_stmt(&mut self, stmt: &Stmt, func: &mut QirFunction) -> Lower<Flow> {
        let line = stmt.span().line;
        self.loc = SourceLoc::new(line, stmt.span().column);
        match stmt {
            Stmt::Let(name, ty, expr, _, _) => {
                let value = self.lower_let(ty, expr, line, func)?;
                Self::name_qubits(name, &value, func);
                self.bind(name, value);
                Ok(Flow::Normal)
            }
            Stmt::Assign(name, expr, _) => {
                let target = Expr::Variable(name.clone(), stmt.span().clone());
                self.lower_assign(&target, &BinaryOp::Assign, expr, line, func)?;
                Ok(Flow::Normal)
            }
            Stmt::Expr(expr, _) => {
                self.eval(expr, func)?;
                Ok(Flow::Normal)
            }
            Stmt::Return(expr, _) => {
                if let Some(expr) = expr {
                    self.eval(expr, func)?;
                }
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
                _ => {
                    let mut branches: Vec<&Stmt> = vec![then_branch];
                    if let Some(e) = else_branch {
                        branches.push(e);
                    }
                    self.runtime_region(
                        &branches,
                        line,
                        "an `if` whose condition depends on a measurement result",
                    )?;
                    Ok(Flow::Normal)
                }
            },
            Stmt::While(cond, body, _) => loop {
                match self.eval(cond, func)? {
                    Val::Bool(false) => return Ok(Flow::Normal),
                    Val::Bool(true) => {
                        self.count_iteration(line)?;
                        match self.with_scope(|b| b.lower_stmt(body, func))? {
                            Flow::Break => return Ok(Flow::Normal),
                            Flow::Return => return Ok(Flow::Return),
                            Flow::Normal | Flow::Continue => {}
                        }
                    }
                    _ => {
                        self.runtime_region(
                            &[body],
                            line,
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
                    return self.fail(line, "range() step must not be zero");
                }
                let mut i = start;
                while (step > 0 && i < end) || (step < 0 && i > end) {
                    self.count_iteration(line)?;
                    let flow = self.with_scope(|b| {
                        b.bind(var, Val::Int(i));
                        b.lower_stmt(body, func)
                    })?;
                    match flow {
                        Flow::Break => break,
                        Flow::Return => return Ok(Flow::Return),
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
                line,
                "`qif` is parsed but not supported: quantum-controlled branching has no lowering yet (use controlled gates such as CNOT)",
            ),
            Stmt::Break(_) => Ok(Flow::Break),
            Stmt::Continue(_) => Ok(Flow::Continue),
            Stmt::TypeAlias(..) | Stmt::StructDef(..) => Ok(Flow::Normal),
        }
    }

    fn count_iteration(&mut self, line: usize) -> Lower<()> {
        self.iterations += 1;
        if self.iterations > MAX_UNROLLED_ITERATIONS {
            return self.fail(
                line,
                format!(
                    "Loop unrolling exceeded {} iterations; loops must have small compile-time bounds",
                    MAX_UNROLLED_ITERATIONS
                ),
            );
        }
        Ok(())
    }

    /// A region (branch or loop body) whose execution depends on run-time
    /// data. It is accepted only if it contains no quantum operations; any
    /// classical variable it assigns becomes run-time valued.
    fn runtime_region(&mut self, stmts: &[&Stmt], line: usize, what: &str) -> Lower<()> {
        if stmts.iter().any(|s| stmt_is_quantum(s)) {
            return self.fail(
                line,
                format!(
                    "Quantum operations inside {} are not supported by the OpenQASM 2.0 backend yet (classical feed-forward is planned)",
                    what
                ),
            );
        }
        let mut assigned = Vec::new();
        let mut diverges = false;
        for s in stmts {
            collect_assigned(s, &mut assigned, &mut diverges);
        }
        for name in assigned {
            if let Some(slot) = self.lookup_mut(&name) {
                if !matches!(slot, Val::Cbit(_)) {
                    *slot = Val::Runtime;
                }
            }
        }
        if diverges && self.divergence.is_none() {
            self.divergence = Some(format!("{} that may exit early (line {})", what, line));
        }
        self.warn(
            line,
            format!(
                "{} only affects classical values; it is not represented in the OpenQASM output",
                capitalize(what)
            ),
        );
        Ok(())
    }

    fn lower_let(
        &mut self,
        ty: &Type,
        expr: &Expr,
        line: usize,
        func: &mut QirFunction,
    ) -> Lower<Val> {
        match ty {
            Type::Qreg(size) => {
                self.check_unconditional(line)?;
                let bits = match expr {
                    Expr::LiteralQubit(b, _) => b.bits.clone(),
                    _ => vec![0; *size],
                };
                let qubits = (0..*size)
                    .map(|i| Val::Qubit(self.alloc_qubit(bits.get(i) == Some(&1), func)))
                    .collect();
                Ok(Val::Array(qubits))
            }
            Type::Array(elem, size) => {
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
            Type::Cbit => {
                if matches!(expr, Expr::Measure(..)) {
                    self.eval(expr, func)
                } else {
                    // A cbit holding a classical constant: give it a slot so
                    // that it can later receive a measurement result.
                    self.eval(expr, func)?;
                    Ok(Val::Cbit(self.alloc_cbit(func)))
                }
            }
            Type::Float => match self.eval(expr, func)? {
                Val::Int(i) => Ok(Val::Float(i as f64)),
                v => Ok(v),
            },
            _ => self.eval(expr, func),
        }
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
        cbit
    }

    // ----------------------------------------------------------- assignments

    fn lower_assign(
        &mut self,
        target: &Expr,
        op: &BinaryOp,
        rhs: &Expr,
        line: usize,
        func: &mut QirFunction,
    ) -> Lower<Val> {
        // `c = measure(q)` / `c[i] = measure(q)`: measure straight into the slot.
        if *op == BinaryOp::Assign {
            if let Expr::Measure(arg, _) = rhs {
                if let Val::Cbit(slot) = self.eval_place(target, func)?.current {
                    let qubit = self.qubit_operand(arg, line, func)?;
                    self.check_unconditional(line)?;
                    self.loc = SourceLoc::new(rhs.span().line, rhs.span().column);
                    self.emit(func, QirOp::Measure { qubit, cbit: slot });
                    return Ok(Val::Cbit(slot));
                }
            }
        }

        let new_value = self.eval(rhs, func)?;
        let new_value = if *op == BinaryOp::Assign {
            new_value
        } else {
            let current = self.eval(target, func)?;
            let arith = match op {
                BinaryOp::AddAssign => BinaryOp::Add,
                BinaryOp::SubAssign => BinaryOp::Sub,
                BinaryOp::MulAssign => BinaryOp::Mul,
                _ => BinaryOp::Div,
            };
            self.fold_binary(&arith, current, new_value, line)?
        };

        let place = self.eval_place(target, func)?;
        match place.into_slot(self) {
            Some(slot) => {
                *slot = match (&*slot, new_value.clone()) {
                    // A cbit slot keeps its identity; its content is run-time data.
                    (Val::Cbit(_), _) => slot.clone(),
                    (Val::Float(_), Val::Int(i)) => Val::Float(i as f64),
                    (_, v) => v,
                };
                Ok(new_value)
            }
            None => self.fail(line, "Unsupported assignment target"),
        }
    }

    /// Resolve an lvalue to a description of where it lives.
    fn eval_place(&mut self, target: &Expr, func: &mut QirFunction) -> Lower<Place> {
        let line = target.span().line;
        match target {
            Expr::Variable(name, _) => Ok(Place {
                root: name.clone(),
                path: Vec::new(),
                current: self.lookup(name).cloned().unwrap_or(Val::Runtime),
            }),
            Expr::Index(base, index, _) => {
                let mut place = self.eval_place(base, func)?;
                let idx = self.const_int(index, func, "an index")?;
                let elem = match &place.current {
                    Val::Array(items) => {
                        match usize::try_from(idx).ok().and_then(|i| items.get(i)) {
                            Some(v) => v.clone(),
                            None => {
                                return self.fail(
                                    line,
                                    format!(
                                        "Index {} is out of bounds for size {}",
                                        idx,
                                        items.len()
                                    ),
                                )
                            }
                        }
                    }
                    _ => return self.fail(line, "Cannot index this value"),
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
                    None => self.fail(line, format!("Cannot access field '{}'", field)),
                }
            }
            _ => self.fail(line, "Unsupported assignment target"),
        }
    }

    // ------------------------------------------------------------ expressions

    fn const_int(&mut self, expr: &Expr, func: &mut QirFunction, what: &str) -> Lower<i64> {
        match self.eval(expr, func)? {
            Val::Int(i) => Ok(i),
            _ => self.fail(
                expr.span().line,
                format!(
                    "{} must be a compile-time integer constant",
                    capitalize(what)
                ),
            ),
        }
    }

    fn eval(&mut self, expr: &Expr, func: &mut QirFunction) -> Lower<Val> {
        let line = expr.span().line;
        match expr {
            Expr::LiteralInt(v, _) => Ok(Val::Int(*v)),
            Expr::LiteralFloat(v, _) => Ok(Val::Float(*v)),
            Expr::LiteralBool(v, _) => Ok(Val::Bool(*v)),
            Expr::LiteralString(v, _) => Ok(Val::Str(v.clone())),
            Expr::LiteralQubit(bits, _) => {
                self.check_unconditional(line)?;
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
            Expr::Variable(name, _) => match self.lookup(name) {
                Some(v) => Ok(v.clone()),
                None => self.fail(line, format!("Unknown variable '{}'", name)),
            },
            Expr::BinaryOp(lhs, op, rhs, _) => match op {
                BinaryOp::Assign
                | BinaryOp::AddAssign
                | BinaryOp::SubAssign
                | BinaryOp::MulAssign
                | BinaryOp::DivAssign => self.lower_assign(lhs, op, rhs, line, func),
                _ => {
                    let l = self.eval(lhs, func)?;
                    let r = self.eval(rhs, func)?;
                    self.fold_binary(op, l, r, line)
                }
            },
            Expr::UnaryOp(op, operand, _) => match (op, self.eval(operand, func)?) {
                (UnaryOp::Neg, Val::Int(i)) => match i.checked_neg() {
                    Some(v) => Ok(Val::Int(v)),
                    None => self.fail(line, "Integer overflow in negation"),
                },
                (UnaryOp::Neg, Val::Float(f)) => Ok(Val::Float(-f)),
                (UnaryOp::Not, Val::Bool(b)) => Ok(Val::Bool(!b)),
                (_, Val::Runtime) | (_, Val::Cbit(_)) => Ok(Val::Runtime),
                (op, _) => self.fail(line, format!("Unsupported unary operator {:?}", op)),
            },
            Expr::Call(name, _, _) => self.fail(
                line,
                format!(
                    "Call to user-defined function '{}' is not supported by the OpenQASM backend yet (function inlining is planned); write the operations inline in `main`",
                    name
                ),
            ),
            Expr::Measure(arg, _) => {
                let qubit = self.qubit_operand(arg, line, func)?;
                self.check_unconditional(line)?;
                self.loc = SourceLoc::new(line, expr.span().column);
                let cbit = self.alloc_cbit(func);
                self.emit(func, QirOp::Measure { qubit, cbit });
                Ok(Val::Cbit(cbit))
            }
            Expr::GateApply(gate, args, span) => {
                self.lower_gate(gate, args, SourceLoc::new(span.line, span.column), func)
            }
            Expr::Index(base, index, _) => {
                let base = self.eval(base, func)?;
                let idx = self.const_int(index, func, "an index")?;
                match base {
                    Val::Array(items) => {
                        match usize::try_from(idx).ok().and_then(|i| items.get(i)) {
                            Some(v) => Ok(v.clone()),
                            None => self.fail(
                                line,
                                format!("Index {} is out of bounds for size {}", idx, items.len()),
                            ),
                        }
                    }
                    _ => self.fail(line, "Cannot index this value"),
                }
            }
            Expr::MemberAccess(base, field, _) => {
                let base = self.eval(base, func)?;
                match member(&base, field) {
                    Some(v) => Ok(v),
                    None => self.fail(line, format!("Cannot access field '{}'", field)),
                }
            }
            Expr::Tuple(items, _) => {
                let mut vals = Vec::new();
                for item in items {
                    vals.push(self.eval(item, func)?);
                }
                Ok(Val::Tuple(vals))
            }
            Expr::StructLiteral(_, fields, _) => {
                let mut vals = Vec::new();
                for (name, value) in fields {
                    vals.push((name.clone(), self.eval(value, func)?));
                }
                Ok(Val::Struct(vals))
            }
        }
    }

    fn fold_binary(&mut self, op: &BinaryOp, l: Val, r: Val, line: usize) -> Lower<Val> {
        use Val::*;
        let is_runtime = |v: &Val| matches!(v, Runtime | Cbit(_));
        if is_runtime(&l) || is_runtime(&r) {
            return Ok(Runtime);
        }
        let as_f = |v: &Val| match v {
            Int(i) => Some(*i as f64),
            Float(f) => Some(*f),
            _ => None,
        };
        let result = match (op, &l, &r) {
            (BinaryOp::Add, Int(a), Int(b)) => a.checked_add(*b).map(Int),
            (BinaryOp::Sub, Int(a), Int(b)) => a.checked_sub(*b).map(Int),
            (BinaryOp::Mul, Int(a), Int(b)) => a.checked_mul(*b).map(Int),
            (BinaryOp::Div, Int(_), Int(0)) => return self.fail(line, "Division by zero"),
            (BinaryOp::Div, Int(a), Int(b)) => a.checked_div(*b).map(Int),
            (BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div, _, _) => {
                match (as_f(&l), as_f(&r)) {
                    (Some(a), Some(b)) => Some(Float(match op {
                        BinaryOp::Add => a + b,
                        BinaryOp::Sub => a - b,
                        BinaryOp::Mul => a * b,
                        _ => a / b,
                    })),
                    _ => None,
                }
            }
            (BinaryOp::Eq | BinaryOp::Neq, _, _) => {
                let eq = match (as_f(&l), as_f(&r)) {
                    (Some(a), Some(b)) => a == b,
                    _ => l == r,
                };
                Some(Bool(if *op == BinaryOp::Eq { eq } else { !eq }))
            }
            (BinaryOp::Lt | BinaryOp::Gt | BinaryOp::Le | BinaryOp::Ge, _, _) => {
                match (as_f(&l), as_f(&r)) {
                    (Some(a), Some(b)) => Some(Bool(match op {
                        BinaryOp::Lt => a < b,
                        BinaryOp::Gt => a > b,
                        BinaryOp::Le => a <= b,
                        _ => a >= b,
                    })),
                    _ => None,
                }
            }
            (BinaryOp::And, Bool(a), Bool(b)) => Some(Bool(*a && *b)),
            (BinaryOp::Or, Bool(a), Bool(b)) => Some(Bool(*a || *b)),
            (BinaryOp::Xor, Bool(a), Bool(b)) => Some(Bool(*a ^ *b)),
            _ => None,
        };
        match result {
            Some(v) => Ok(v),
            None => self.fail(
                line,
                format!(
                    "Cannot evaluate {:?} on these operands at compile time (or integer overflow)",
                    op
                ),
            ),
        }
    }

    /// Evaluate an expression that must denote exactly one qubit.
    fn qubit_operand(
        &mut self,
        expr: &Expr,
        line: usize,
        func: &mut QirFunction,
    ) -> Lower<QubitId> {
        match self.eval(expr, func)? {
            Val::Qubit(q) => Ok(q),
            Val::Array(_) => self.fail(
                line,
                "Expected a single qubit but found a register; index it, e.g. q[0]",
            ),
            other => self.fail(
                line,
                format!(
                    "Operand does not resolve to a qubit (found {})",
                    describe(&other)
                ),
            ),
        }
    }

    fn lower_gate(
        &mut self,
        gate: &AstGate,
        args: &[Expr],
        loc: SourceLoc,
        func: &mut QirFunction,
    ) -> Lower<Val> {
        let line = loc.line;
        let angle = match gate {
            AstGate::RX(a) | AstGate::RY(a) | AstGate::RZ(a) => match self.eval(a, func)? {
                Val::Int(i) => Some(i as f64),
                Val::Float(f) if f.is_finite() => Some(f),
                Val::Float(_) => return self.fail(line, "Rotation angle is not a finite number"),
                _ => {
                    return self.fail(
                        line,
                        "Rotation angle must be a compile-time numeric constant",
                    )
                }
            },
            _ => None,
        };
        let qir_gate = match QirGate::from_ast_gate(gate, angle) {
            Some(g) => g,
            None => return self.fail(line, "Unsupported gate"),
        };

        let mut operands = Vec::new();
        for arg in args {
            operands.push(self.eval(arg, func)?);
        }

        // Operand evaluation may have moved `self.loc`; tag the gate with its own position.
        self.loc = loc;

        // Single-qubit gate on a whole register: apply it to every element.
        if operands.len() == 1 {
            if let Val::Array(items) = &operands[0] {
                let mut qubits = Vec::new();
                for item in items {
                    match item {
                        Val::Qubit(q) => qubits.push(*q),
                        other => {
                            return self.fail(
                                line,
                                format!(
                                    "Gate operand does not resolve to a qubit (found {})",
                                    describe(other)
                                ),
                            )
                        }
                    }
                }
                self.check_unconditional(line)?;
                for q in &qubits {
                    self.emit(
                        func,
                        QirOp::ApplyGate {
                            gate: qir_gate.clone(),
                            args: vec![QirValue::Qubit(*q)],
                            result: None,
                        },
                    );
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
                            line,
                            format!(
                                "The same qubit ({}) is passed more than once to one gate",
                                q
                            ),
                        );
                    }
                    qubits.push(*q)
                }
                other => {
                    return self.fail(
                        line,
                        format!(
                            "Gate operand does not resolve to a qubit (found {})",
                            describe(other)
                        ),
                    )
                }
            }
        }
        if qubits.len() != qir_gate.arity() {
            return self.fail(
                line,
                format!(
                    "Gate expects {} qubit(s), got {}",
                    qir_gate.arity(),
                    qubits.len()
                ),
            );
        }

        self.check_unconditional(line)?;
        self.emit(
            func,
            QirOp::ApplyGate {
                gate: qir_gate,
                args: qubits.iter().map(|q| QirValue::Qubit(*q)).collect(),
                result: None,
            },
        );
        Ok(Val::Qubit(qubits[0]))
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
    fn into_slot(self, builder: &mut QirBuilder) -> Option<&mut Val> {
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
        Val::Cbit(_) => "a cbit",
        Val::Array(_) => "an array",
        Val::Tuple(_) => "a tuple",
        Val::Struct(_) => "a struct",
        Val::Runtime => "a run-time value",
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Does a statement (syntactically) contain any quantum operation?
fn stmt_is_quantum(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::Let(_, ty, expr, _, _) => {
            matches!(ty, Type::Qreg(_) | Type::Qubit) || expr_is_quantum(expr)
        }
        Stmt::Assign(_, e, _) | Stmt::Expr(e, _) => expr_is_quantum(e),
        Stmt::Return(e, _) => e.as_ref().is_some_and(expr_is_quantum),
        Stmt::Block(stmts, _) => stmts.iter().any(stmt_is_quantum),
        Stmt::If(c, t, e, _) => {
            expr_is_quantum(c) || stmt_is_quantum(t) || e.as_deref().is_some_and(stmt_is_quantum)
        }
        Stmt::While(c, b, _) => expr_is_quantum(c) || stmt_is_quantum(b),
        Stmt::ForRange(_, _, _, _, b, _) | Stmt::QForRange(_, _, _, _, b, _) => stmt_is_quantum(b),
        Stmt::QIf(..) => true,
        _ => false,
    }
}

fn expr_is_quantum(expr: &Expr) -> bool {
    match expr {
        Expr::Measure(..) | Expr::GateApply(..) | Expr::LiteralQubit(..) | Expr::Call(..) => true,
        Expr::BinaryOp(l, _, r, _) => expr_is_quantum(l) || expr_is_quantum(r),
        Expr::UnaryOp(_, e, _) => expr_is_quantum(e),
        Expr::Index(b, i, _) => expr_is_quantum(b) || expr_is_quantum(i),
        Expr::MemberAccess(b, _, _) => expr_is_quantum(b),
        Expr::Tuple(items, _) => items.iter().any(expr_is_quantum),
        Expr::StructLiteral(_, fields, _) => fields.iter().any(|(_, e)| expr_is_quantum(e)),
        _ => false,
    }
}

/// Collect variables assigned in a statement, and whether it can leave the
/// enclosing region early (`return`/`break`/`continue`).
fn collect_assigned(stmt: &Stmt, out: &mut Vec<String>, diverges: &mut bool) {
    fn in_expr(expr: &Expr, out: &mut Vec<String>) {
        if let Expr::BinaryOp(lhs, op, rhs, _) = expr {
            if matches!(
                op,
                BinaryOp::Assign
                    | BinaryOp::AddAssign
                    | BinaryOp::SubAssign
                    | BinaryOp::MulAssign
                    | BinaryOp::DivAssign
            ) {
                let mut root = lhs.as_ref();
                while let Expr::Index(b, _, _) | Expr::MemberAccess(b, _, _) = root {
                    root = b;
                }
                if let Expr::Variable(name, _) = root {
                    out.push(name.clone());
                }
            }
            in_expr(lhs, out);
            in_expr(rhs, out);
        }
    }
    match stmt {
        Stmt::Assign(name, e, _) => {
            out.push(name.clone());
            in_expr(e, out);
        }
        Stmt::Expr(e, _) | Stmt::Let(_, _, e, _, _) => in_expr(e, out),
        Stmt::Block(stmts, _) => stmts
            .iter()
            .for_each(|s| collect_assigned(s, out, diverges)),
        Stmt::If(_, t, e, _) | Stmt::QIf(_, t, e, _) => {
            collect_assigned(t, out, diverges);
            if let Some(e) = e {
                collect_assigned(e, out, diverges);
            }
        }
        Stmt::While(_, b, _)
        | Stmt::ForRange(_, _, _, _, b, _)
        | Stmt::QForRange(_, _, _, _, b, _) => collect_assigned(b, out, diverges),
        Stmt::Return(..) | Stmt::Break(_) | Stmt::Continue(_) => *diverges = true,
        _ => {}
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
