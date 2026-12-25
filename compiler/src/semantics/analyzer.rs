// src/semantics/analyzer.rs - type checking and scope analysis
//
// Affine (ownership) rules for quantum values are enforced separately by
// `OwnershipChecker`, which runs after this pass succeeds.
use crate::ast::{BinaryOp, Expr, Function, Gate, Program, Span, Stmt, Type, UnaryOp};
use crate::lexer::is_gate_name;
use crate::promise::check_form;
use crate::qir::builder::trial::is_setting;
use crate::semantics::errors::SemanticError;
use crate::semantics::symbols::{Symbol, SymbolTable, TypeRegistry};
use std::collections::{HashMap, HashSet};

#[derive(Debug)]
pub struct SemanticAnalyzer {
    pub symbol_table: SymbolTable,
    pub type_registry: TypeRegistry,
    pub errors: Vec<SemanticError>,
    pub warnings: Vec<String>,
    pub current_function: Option<String>,
    pub current_return_type: Option<Type>,
    pub loop_depth: usize,
    /// Every call to a user function: caller, callee and where the call is.
    calls: Vec<(String, String, Span)>,
}

impl Default for SemanticAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl SemanticAnalyzer {
    pub fn new() -> Self {
        Self {
            symbol_table: SymbolTable::new(),
            type_registry: TypeRegistry::new(),
            errors: Vec::new(),
            warnings: Vec::new(),
            current_function: None,
            current_return_type: None,
            loop_depth: 0,
            calls: Vec::new(),
        }
    }

    pub fn analyze_program(&mut self, program: &Program) -> Result<(), Vec<SemanticError>> {
        // PASS 1: collect type aliases, structs and all function signatures, so
        // functions may be called before (or from within) their definition.
        self.collect_definitions(program);

        if !self.errors.is_empty() {
            return Err(self.errors.clone());
        }

        // PASS 2: analyze function bodies
        for function in &program.functions {
            self.analyze_function(function);
        }
        for function in &program.functions {
            self.analyze_promises(function, program);
        }
        self.check_recursion(program);

        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(self.errors.clone())
        }
    }

    /// Calls are inlined, so a function must never lead back to itself.
    fn check_recursion(&mut self, program: &Program) {
        let mut calls: HashMap<String, Vec<(String, Span)>> = HashMap::new();
        for (caller, callee, span) in std::mem::take(&mut self.calls) {
            calls.entry(caller).or_default().push((callee, span));
        }

        let mut done: HashSet<&str> = HashSet::new();
        for function in &program.functions {
            // The chain of calls being followed; each entry is a function and
            // the number of its calls already looked at.
            let mut chain: Vec<(&str, usize)> = Vec::new();
            if !done.contains(function.name.as_str()) {
                chain.push((&function.name, 0));
            }
            while let Some((caller, seen)) = chain.last_mut() {
                let Some((callee, span)) = calls.get(*caller).and_then(|c| c.get(*seen)) else {
                    done.insert(*caller);
                    chain.pop();
                    continue;
                };
                *seen += 1;
                if let Some(start) = chain.iter().position(|(f, _)| f == callee) {
                    let cycle: Vec<&str> = chain[start..].iter().map(|(f, _)| *f).collect();
                    let message = format!(
                        "Function '{}' is recursive: {} -> {}",
                        callee,
                        cycle.join(" -> "),
                        callee
                    );
                    self.error(
                        span,
                        &message,
                        Some("Functions are pasted in at each call, so a function cannot call itself, directly or through others; use a loop"),
                    );
                } else if !done.contains(callee.as_str()) {
                    chain.push((callee, 0));
                }
            }
        }
    }

    fn error(&mut self, span: &Span, message: &str, hint: Option<&str>) {
        self.errors.push(SemanticError::new(span, message, hint));
    }

    fn collect_definitions(&mut self, program: &Program) {
        for type_alias in &program.type_aliases {
            if let Err(e) = self.type_registry.resolve_type(&type_alias.target) {
                self.error(
                    &type_alias.span,
                    &format!("Invalid type alias target: {}", e),
                    Some("Type alias must reference a valid type"),
                );
                continue;
            }

            self.type_registry
                .add_type_alias(type_alias.name.clone(), type_alias.target.clone());

            let symbol = Symbol::TypeAlias {
                name: type_alias.name.clone(),
                target: type_alias.target.clone(),
            };
            if self.symbol_table.insert(symbol).is_err() {
                self.error(
                    &type_alias.span,
                    &format!("Type alias '{}' is already defined", type_alias.name),
                    Some("Type aliases must have unique names"),
                );
            }
        }

        // Register struct names first so that fields may refer to other structs.
        for struct_def in &program.struct_defs {
            if self
                .type_registry
                .struct_defs
                .contains_key(&struct_def.name)
            {
                self.error(
                    &struct_def.span,
                    &format!("Struct '{}' is already defined", struct_def.name),
                    Some("Struct names must be unique"),
                );
                continue;
            }
            self.type_registry.add_struct_def(struct_def.clone());
            let symbol = Symbol::Struct {
                name: struct_def.name.clone(),
                definition: struct_def.clone(),
            };
            if self.symbol_table.insert(symbol).is_err() {
                self.error(
                    &struct_def.span,
                    &format!("Name '{}' is already defined", struct_def.name),
                    Some("Struct names must not clash with other type names"),
                );
            }
        }

        for struct_def in &program.struct_defs {
            for field in &struct_def.fields {
                if let Err(e) = self.type_registry.resolve_type(&field.ty) {
                    self.error(
                        &field.span,
                        &format!("Invalid field type: {}", e),
                        Some("Struct field types must be valid"),
                    );
                }
            }
        }

        for function in &program.functions {
            self.collect_function_signature(function);
        }
    }

    fn collect_function_signature(&mut self, function: &Function) {
        // A call by one of these names always means the built-in operation.
        if is_gate_name(&function.name) || function.name == "measure" {
            self.error(
                &function.span,
                &format!(
                    "Function '{}' has the name of a built-in operation",
                    function.name
                ),
                Some("Gate names are reserved in upper and lower case; rename the function"),
            );
        }

        if let Err(e) = self.type_registry.resolve_type(&function.return_type) {
            self.error(
                &function.span,
                &format!("Invalid return type: {}", e),
                Some("Function return type must be a valid type"),
            );
        }

        for param in &function.params {
            if let Err(e) = self.type_registry.resolve_type(&param.ty) {
                self.error(
                    &param.span,
                    &format!("Invalid parameter type: {}", e),
                    Some("Parameter types must be valid"),
                );
            }
        }

        let symbol = Symbol::Function {
            name: function.name.clone(),
            params: function.params.clone(),
            return_type: function.return_type.clone(),
            defined: true,
        };

        if self.symbol_table.insert(symbol).is_err() {
            self.error(
                &function.span,
                &format!("Function '{}' is already defined", function.name),
                Some("Function names must be unique"),
            );
        }
    }

    fn analyze_function(&mut self, function: &Function) {
        self.current_function = Some(function.name.clone());
        let return_type = self
            .type_registry
            .resolve_type(&function.return_type)
            .unwrap_or(Type::Unit);
        self.current_return_type = Some(return_type.clone());

        self.symbol_table.push_scope();

        for param in &function.params {
            let ty = self
                .type_registry
                .resolve_type(&param.ty)
                .unwrap_or_else(|_| param.ty.clone());
            let symbol = Symbol::Variable {
                name: param.name.clone(),
                ty,
                mutable: param.mutable,
                defined: true,
            };

            if self.symbol_table.insert(symbol).is_err() {
                self.error(
                    &param.span,
                    &format!("Duplicate parameter '{}'", param.name),
                    Some("Parameter names must be unique"),
                );
            }
        }

        for stmt in &function.body {
            self.analyze_statement(stmt);
        }

        if return_type != Type::Unit && !Self::always_returns(&function.body) {
            self.error(
                &function.span,
                &format!(
                    "Function '{}' must return a value of type {:?} on every path",
                    function.name, return_type
                ),
                Some("Add a `return` statement at the end of the function"),
            );
        }

        self.symbol_table.pop_scope();
        self.current_function = None;
        self.current_return_type = None;
    }

    fn analyze_promises(&mut self, function: &Function, program: &Program) {
        for promise in &function.promises {
            for (i, (name, value, span)) in promise.values.iter().enumerate() {
                let param = function.params.iter().find(|p| p.name == *name);
                let Some(param) = param.filter(|p| is_setting(&p.ty, &self.type_registry)) else {
                    let message = match param {
                        Some(_) => format!("'{}' is not a number, bool or string", name),
                        None => format!("'{}' has no parameter '{}'", function.name, name),
                    };
                    self.error(
                        span,
                        &message,
                        Some("Use one digit for each qubit and bit, and `name = value` for other parameters"),
                    );
                    continue;
                };
                if promise.values[..i]
                    .iter()
                    .any(|(other, _, _)| other == name)
                {
                    self.error(
                        span,
                        &format!("'{}' is given twice", name),
                        Some("Give each parameter one value"),
                    );
                }
                if !Self::is_constant(value) {
                    self.error(
                        span,
                        &format!(
                            "The value of '{}' is not a plain number, bool or string",
                            name
                        ),
                        Some("Write the value itself; arithmetic such as `3.14159 / 2` is allowed"),
                    );
                    continue;
                }
                let Ok(actual) = self.analyze_expression(value, span) else {
                    continue;
                };
                let expected = self.type_registry.resolve_type(&param.ty);
                if !expected.is_ok_and(|ty| self.are_types_compatible(&ty, &actual)) {
                    self.error(
                        span,
                        &format!(
                            "Type mismatch for '{}': expected {:?}, found {:?}",
                            name, param.ty, actual
                        ),
                        None,
                    );
                }
            }
        }
        self.errors
            .extend(check_form(function, program, &self.type_registry));
    }

    fn is_constant(expr: &Expr) -> bool {
        match expr {
            Expr::LiteralInt(..)
            | Expr::LiteralFloat(..)
            | Expr::LiteralBool(..)
            | Expr::LiteralString(..) => true,
            Expr::UnaryOp(_, inner, _) => Self::is_constant(inner),
            Expr::BinaryOp(left, op, right, _) => {
                !matches!(
                    op,
                    BinaryOp::Assign
                        | BinaryOp::AddAssign
                        | BinaryOp::SubAssign
                        | BinaryOp::MulAssign
                        | BinaryOp::DivAssign
                ) && Self::is_constant(left)
                    && Self::is_constant(right)
            }
            _ => false,
        }
    }

    /// Conservative "definitely returns" analysis over a statement list.
    fn always_returns(stmts: &[Stmt]) -> bool {
        stmts.iter().any(Self::stmt_always_returns)
    }

    fn stmt_always_returns(stmt: &Stmt) -> bool {
        match stmt {
            Stmt::Return(_, _) => true,
            Stmt::Block(stmts, _) => Self::always_returns(stmts),
            Stmt::If(_, then_branch, Some(else_branch), _) => {
                Self::stmt_always_returns(then_branch) && Self::stmt_always_returns(else_branch)
            }
            _ => false,
        }
    }

    fn analyze_statement(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let(name, ty, expr, mutable, span) => {
                if let Type::Qreg(size) = ty {
                    self.analyze_qreg_declaration(name, *size, expr, *mutable, span);
                } else if let Type::Array(element_type, size) = ty {
                    self.analyze_array_declaration(name, element_type, *size, *mutable, span);
                    // The parser supplies `0` when there is no initializer.
                    if !matches!(expr, Expr::LiteralInt(0, _)) {
                        self.error(
                            expr.span(),
                            "Arrays cannot be initialized with a value",
                            Some(
                                "Declare the array without `=` and assign its elements one by one",
                            ),
                        );
                    }
                } else {
                    self.analyze_let_stmt(name, ty, expr, *mutable, span);
                }
            }

            Stmt::Assign(name, expr, span) => {
                self.analyze_assign_stmt(name, expr, span);
            }

            Stmt::Expr(expr, span) => {
                let _ = self.analyze_expression(expr, span);
            }

            Stmt::Return(expr, span) => {
                self.analyze_return_stmt(expr, span);
            }

            Stmt::Block(stmts, _span) => {
                self.symbol_table.push_scope();
                for stmt in stmts {
                    self.analyze_statement(stmt);
                }
                self.symbol_table.pop_scope();
            }

            Stmt::If(condition, then_branch, else_branch, span) => {
                self.check_condition(condition, span, "if");
                self.analyze_scoped(then_branch);
                if let Some(else_branch) = else_branch {
                    self.analyze_scoped(else_branch);
                }
            }

            Stmt::While(condition, body, span) => {
                self.check_condition(condition, span, "while");
                self.loop_depth += 1;
                self.analyze_scoped(body);
                self.loop_depth -= 1;
            }

            Stmt::ForRange(var_name, start, end, step, body, span)
            | Stmt::QForRange(var_name, start, end, step, body, span) => {
                self.analyze_for_range_stmt(var_name, start, end, step, body, span);
            }

            Stmt::QIf(condition, then_branch, else_branch, span) => {
                let _ = self.analyze_expression(condition, span);
                self.analyze_scoped(then_branch);
                if let Some(else_branch) = else_branch {
                    self.analyze_scoped(else_branch);
                }
            }

            Stmt::TypeAlias(_, _) | Stmt::StructDef(_, _) => {
                // Already handled in collect_definitions
            }

            Stmt::Break(span) => {
                if self.loop_depth == 0 {
                    self.error(
                        span,
                        "Break statement outside loop",
                        Some("Break statements must be inside loops"),
                    );
                }
            }

            Stmt::Continue(span) => {
                if self.loop_depth == 0 {
                    self.error(
                        span,
                        "Continue statement outside loop",
                        Some("Continue statements must be inside loops"),
                    );
                }
            }
        }
    }

    /// Analyze a branch/loop body in its own scope.
    fn analyze_scoped(&mut self, stmt: &Stmt) {
        self.symbol_table.push_scope();
        self.analyze_statement(stmt);
        self.symbol_table.pop_scope();
    }

    fn check_condition(&mut self, condition: &Expr, span: &Span, keyword: &str) {
        if let Ok(ty) = self.analyze_expression(condition, span) {
            if ty != Type::Bool {
                self.error(
                    condition.span(),
                    &format!("`{}` condition must be bool, found {:?}", keyword, ty),
                    Some("Use a comparison such as `x == 1`"),
                );
            }
        }
    }

    fn declare_variable(&mut self, name: &str, ty: Type, mutable: bool, span: &Span) {
        if self.symbol_table.contains(name) {
            self.error(
                span,
                &format!("Variable '{}' already defined in this scope", name),
                Some("Variable names must be unique within the same scope"),
            );
            return;
        }
        let symbol = Symbol::Variable {
            name: name.to_string(),
            ty,
            mutable,
            defined: true,
        };
        let _ = self.symbol_table.insert(symbol);
    }

    fn analyze_qreg_declaration(
        &mut self,
        name: &str,
        size: usize,
        expr: &Expr,
        mutable: bool,
        span: &Span,
    ) {
        if mutable {
            self.error(
                span,
                "Quantum registers cannot be mutable",
                Some("Remove 'mut' keyword from qreg declaration"),
            );
        }
        if size == 0 {
            self.error(
                span,
                "Quantum register size must be at least 1",
                Some("Use: qreg name[n] = |0...0>; with n >= 1"),
            );
        }

        match expr {
            Expr::LiteralQubit(bit_string, _) => {
                if bit_string.bits.len() != size {
                    self.error(
                        span,
                        &format!(
                            "Bit string length {} doesn't match qreg size {}",
                            bit_string.bits.len(),
                            size
                        ),
                        Some("Bit string must have same length as qreg size"),
                    );
                }
            }
            // Another register moved in, e.g. the result of a call.
            _ => match self.analyze_expression_type(expr) {
                Ok(Type::Qreg(actual)) if actual == size => {}
                Ok(actual) => self.error(
                    span,
                    &format!(
                        "Type mismatch: variable declared as {:?} but expression has type {:?}",
                        Type::Qreg(size),
                        actual
                    ),
                    Some("Use syntax: qreg name[size] = |bits...>;"),
                ),
                Err(e) => self.error(expr.span(), &e, None),
            },
        }

        self.declare_variable(name, Type::Qreg(size), false, span);
    }

    fn analyze_array_declaration(
        &mut self,
        name: &str,
        element_type: &Type,
        size: usize,
        mutable: bool,
        span: &Span,
    ) {
        if let Err(e) = self.type_registry.resolve_type(element_type) {
            self.error(
                span,
                &format!("Invalid array element type: {}", e),
                Some("Array element type must be a valid type"),
            );
        }
        if let Ok(true) = self.type_registry.is_quantum_type(element_type) {
            self.error(
                span,
                "Arrays of quantum values are not supported",
                Some("Use a quantum register: qreg name[n] = |0...0>;"),
            );
        }

        self.declare_variable(
            name,
            Type::Array(Box::new(element_type.clone()), size),
            mutable,
            span,
        );
    }

    fn analyze_let_stmt(&mut self, name: &str, ty: &Type, expr: &Expr, mutable: bool, span: &Span) {
        let resolved_ty = match self.type_registry.resolve_type(ty) {
            Ok(t) => t,
            Err(e) => {
                self.error(
                    span,
                    &format!("Invalid type in variable declaration: {}", e),
                    Some("Variable type must be a valid type"),
                );
                return;
            }
        };

        if mutable {
            if let Ok(true) = self.type_registry.is_quantum_type(&resolved_ty) {
                self.error(
                    span,
                    "Quantum types cannot be mutable",
                    Some("Remove 'mut' keyword from quantum variable declaration"),
                );
            }
        }

        if let (Type::Qubit, Expr::LiteralQubit(bits, _)) = (&resolved_ty, expr) {
            if bits.bits.len() != 1 {
                self.error(
                    span,
                    &format!(
                        "A single qubit must be initialized with |0> or |1>, found {}",
                        bits
                    ),
                    Some("Use a register for multiple qubits: qreg q[n] = |...>;"),
                );
            }
        }

        match self.analyze_expression_type(expr) {
            Ok(expr_ty) => {
                if !self.are_types_compatible(&resolved_ty, &expr_ty) {
                    self.error(
                        span,
                        &format!(
                            "Type mismatch: variable declared as {:?} but expression has type {:?}",
                            resolved_ty, expr_ty
                        ),
                        Some("Variable type and expression type must be compatible"),
                    );
                }
            }
            Err(e) => {
                self.error(
                    expr.span(),
                    &e,
                    Some("Expression type could not be determined"),
                );
            }
        }

        self.declare_variable(name, resolved_ty, mutable, span);
    }

    fn analyze_assign_stmt(&mut self, name: &str, expr: &Expr, span: &Span) {
        let target = Expr::Variable(name.to_string(), span.clone());
        if let Err(e) = self.check_assignment(&target, &BinaryOp::Assign, expr) {
            self.error(span, &e, None);
        }
    }

    /// Check an assignment `lhs <op>= rhs` and return the assigned type.
    fn check_assignment(&mut self, lhs: &Expr, op: &BinaryOp, rhs: &Expr) -> Result<Type, String> {
        let root = Self::root_variable(lhs).ok_or_else(|| {
            "Left-hand side of an assignment must be a variable, an element or a field".to_string()
        })?;
        let (root_ty, mutable, _) = self
            .symbol_table
            .lookup_variable(&root)
            .map(|(t, m, d)| (t.clone(), m, d))
            .ok_or_else(|| format!("Variable '{}' not found", root))?;

        let target_ty = self.analyze_expression_type(lhs)?;

        if let Ok(true) = self.type_registry.is_quantum_type(&target_ty) {
            return Err(format!(
                "Cannot reassign quantum value '{}': quantum values are affine; apply gates in place instead (e.g. `H(q);`)",
                root
            ));
        }
        if let Ok(true) = self.type_registry.is_quantum_type(&root_ty) {
            if !matches!(lhs, Expr::Variable(..)) {
                return Err(format!(
                    "Cannot assign into '{}', which holds quantum values",
                    root
                ));
            }
        }
        if !mutable {
            return Err(format!(
                "Cannot assign to immutable variable '{}' (declare it with `let mut`)",
                root
            ));
        }

        let rhs_ty = self.analyze_expression_type(rhs)?;
        match op {
            BinaryOp::Assign => {
                if !self.are_types_compatible(&target_ty, &rhs_ty) {
                    return Err(format!(
                        "Type mismatch in assignment: target is {:?} but expression is {:?}",
                        target_ty, rhs_ty
                    ));
                }
            }
            _ => {
                let arith = match op {
                    BinaryOp::AddAssign => BinaryOp::Add,
                    BinaryOp::SubAssign => BinaryOp::Sub,
                    BinaryOp::MulAssign => BinaryOp::Mul,
                    _ => BinaryOp::Div,
                };
                let result = self.check_arithmetic_types(&target_ty, &rhs_ty, arith)?;
                if !self.are_types_compatible(&target_ty, &result) {
                    return Err(format!(
                        "Compound assignment would change the type of '{}' from {:?} to {:?}",
                        root, target_ty, result
                    ));
                }
            }
        }
        Ok(target_ty)
    }

    /// The variable at the root of an lvalue such as `a`, `a[1]` or `a.b`.
    fn root_variable(expr: &Expr) -> Option<String> {
        match expr {
            Expr::Variable(name, _) => Some(name.clone()),
            Expr::Index(base, _, _) | Expr::MemberAccess(base, _, _) => Self::root_variable(base),
            _ => None,
        }
    }

    fn analyze_expression(&mut self, expr: &Expr, span: &Span) -> Result<Type, ()> {
        match self.analyze_expression_type(expr) {
            Ok(ty) => Ok(ty),
            Err(e) => {
                let span = if expr.span().line > 0 {
                    expr.span()
                } else {
                    span
                };
                self.error(span, &e, None);
                Err(())
            }
        }
    }

    fn analyze_expression_type(&mut self, expr: &Expr) -> Result<Type, String> {
        match expr {
            Expr::LiteralInt(_, _) => Ok(Type::Int),
            Expr::LiteralFloat(_, _) => Ok(Type::Float),
            Expr::LiteralBool(_, _) => Ok(Type::Bool),
            Expr::LiteralString(_, _) => Ok(Type::String),
            Expr::LiteralQubit(bits, _) => {
                if bits.bits.len() == 1 {
                    Ok(Type::Qubit)
                } else {
                    Ok(Type::Qreg(bits.bits.len()))
                }
            }

            Expr::Variable(name, _) => {
                let (ty, _, _) = self
                    .symbol_table
                    .lookup_variable(name)
                    .ok_or_else(|| format!("Variable '{}' not found", name))?;
                self.type_registry.resolve_type(ty)
            }

            Expr::BinaryOp(left, op, right, _) => match op {
                BinaryOp::Assign
                | BinaryOp::AddAssign
                | BinaryOp::SubAssign
                | BinaryOp::MulAssign
                | BinaryOp::DivAssign => self.check_assignment(left, op, right),
                _ => {
                    let left_ty = self.analyze_expression_type(left)?;
                    let right_ty = self.analyze_expression_type(right)?;
                    match op {
                        BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div => {
                            self.check_arithmetic_types(&left_ty, &right_ty, op.clone())
                        }
                        BinaryOp::Eq | BinaryOp::Neq => {
                            self.check_equality_types(&left_ty, &right_ty)
                        }
                        BinaryOp::Lt | BinaryOp::Gt | BinaryOp::Le | BinaryOp::Ge => {
                            self.check_relational_types(&left_ty, &right_ty)
                        }
                        _ => self.check_logical_types(&left_ty, &right_ty),
                    }
                }
            },

            Expr::UnaryOp(op, operand, _) => {
                let operand_ty = self.analyze_expression_type(operand)?;
                match op {
                    UnaryOp::Neg => {
                        if matches!(operand_ty, Type::Int | Type::Float) {
                            Ok(operand_ty)
                        } else {
                            Err(format!("Cannot apply negation to type {:?}", operand_ty))
                        }
                    }
                    UnaryOp::Not => {
                        if matches!(operand_ty, Type::Bool) {
                            Ok(Type::Bool)
                        } else {
                            Err(format!("Cannot apply logical NOT to type {:?}", operand_ty))
                        }
                    }
                    other => Err(format!("Unary operator {:?} is not supported", other)),
                }
            }

            Expr::Call(name, args, span) => {
                if let Some(caller) = &self.current_function {
                    self.calls
                        .push((caller.clone(), name.clone(), span.clone()));
                }
                let (params, return_type, _) = self
                    .symbol_table
                    .lookup_function(name)
                    .ok_or_else(|| format!("Function '{}' not found", name))?;

                if args.len() != params.len() {
                    return Err(format!(
                        "Function '{}' expects {} arguments, got {}",
                        name,
                        params.len(),
                        args.len()
                    ));
                }

                for (i, (arg, param)) in args.iter().zip(params.iter()).enumerate() {
                    let arg_ty = self.analyze_expression_type(arg)?;
                    let param_ty = self.type_registry.resolve_type(&param.ty)?;
                    if !self.are_types_compatible(&param_ty, &arg_ty) {
                        return Err(format!(
                            "Argument {} of '{}' ('{}') expects {:?}, got {:?}",
                            i + 1,
                            name,
                            param.name,
                            param_ty,
                            arg_ty
                        ));
                    }
                }

                self.type_registry.resolve_type(&return_type)
            }

            Expr::Measure(qubit_expr, _) => {
                let qubit_ty = self.analyze_expression_type(qubit_expr)?;
                match qubit_ty {
                    Type::Qubit => Ok(Type::Cbit),
                    Type::Qreg(_) => Err(
                        "measure() takes a single qubit; measure register elements individually, e.g. `measure(q[i])` in a loop"
                            .to_string(),
                    ),
                    other => Err(format!("Cannot measure non-qubit type {:?}", other)),
                }
            }

            Expr::GateApply(gate, args, _) => {
                let expected_arity = gate.arity();
                if args.len() != expected_arity {
                    return Err(format!(
                        "Gate {} expects {} qubit argument(s), got {}",
                        gate_name(gate),
                        expected_arity,
                        args.len()
                    ));
                }

                if let Gate::RX(angle) | Gate::RY(angle) | Gate::RZ(angle) = gate.as_ref() {
                    let angle_ty = self.analyze_expression_type(angle)?;
                    if !matches!(angle_ty, Type::Int | Type::Float) {
                        return Err(format!(
                            "Rotation angle of {} must be a number, found {:?}",
                            gate_name(gate),
                            angle_ty
                        ));
                    }
                }

                let mut first = None;
                for arg in args {
                    let ty = self.analyze_expression_type(arg)?;
                    match ty {
                        Type::Qubit => {}
                        Type::Qreg(_) if expected_arity == 1 => {}
                        Type::Qreg(_) => {
                            return Err(format!(
                                "Gate {} cannot be applied to a whole register; pass individual qubits such as q[0]",
                                gate_name(gate)
                            ))
                        }
                        other => {
                            return Err(format!(
                                "Gate {} expects qubit operands, found {:?}",
                                gate_name(gate),
                                other
                            ))
                        }
                    }
                    first.get_or_insert(ty);
                }
                Ok(first.unwrap_or(Type::Unit))
            }

            Expr::Index(array_expr, index_expr, _) => {
                let array_ty = self.analyze_expression_type(array_expr)?;
                let index_ty = self.analyze_expression_type(index_expr)?;

                if !matches!(index_ty, Type::Int) {
                    return Err(format!("Array index must be int, got {:?}", index_ty));
                }
                if let (Expr::LiteralInt(i, _), Type::Qreg(n) | Type::Array(_, n)) =
                    (index_expr.as_ref(), &array_ty)
                {
                    if *i < 0 || *i as usize >= *n {
                        return Err(format!("Index {} is out of bounds for size {}", i, n));
                    }
                }

                match array_ty {
                    Type::Array(elem_type, _) => Ok(*elem_type),
                    Type::Qreg(_) => Ok(Type::Qubit),
                    _ => Err(format!("Cannot index type {:?}", array_ty)),
                }
            }

            Expr::MemberAccess(base_expr, field_name, _) => {
                let base_ty = self.analyze_expression_type(base_expr)?;

                match base_ty {
                    Type::Named(name) => {
                        let struct_def = self
                            .type_registry
                            .get_struct_def(&name)
                            .cloned()
                            .ok_or_else(|| format!("'{}' is not a struct", name))?;

                        for field in &struct_def.fields {
                            if field.name == *field_name {
                                return self.type_registry.resolve_type(&field.ty);
                            }
                        }

                        Err(format!("Struct '{}' has no field '{}'", name, field_name))
                    }
                    Type::Tuple(types) => {
                        if let Ok(index) = field_name.parse::<usize>() {
                            if index < types.len() {
                                return self.type_registry.resolve_type(&types[index]);
                            }
                        }
                        Err(format!("Invalid tuple field '{}'", field_name))
                    }
                    _ => Err(format!(
                        "Cannot access field '{}' on type {:?}",
                        field_name, base_ty
                    )),
                }
            }

            Expr::Tuple(elements, _) => {
                let mut element_types = Vec::new();
                for element in elements {
                    element_types.push(self.analyze_expression_type(element)?);
                }
                Ok(Type::Tuple(element_types))
            }

            Expr::StructLiteral(struct_name, fields, _) => {
                let struct_def = self
                    .type_registry
                    .get_struct_def(struct_name)
                    .cloned()
                    .ok_or_else(|| format!("Struct '{}' not defined", struct_name))?;

                for struct_field in &struct_def.fields {
                    if !fields
                        .iter()
                        .any(|(field_name, _)| field_name == &struct_field.name)
                    {
                        return Err(format!(
                            "Missing field '{}' in struct literal",
                            struct_field.name
                        ));
                    }
                }

                for (field_name, value) in fields {
                    let field = struct_def
                        .fields
                        .iter()
                        .find(|f| &f.name == field_name)
                        .ok_or_else(|| {
                            format!("Struct '{}' has no field '{}'", struct_name, field_name)
                        })?;
                    let expected = self.type_registry.resolve_type(&field.ty)?;
                    let actual = self.analyze_expression_type(value)?;
                    if !self.are_types_compatible(&expected, &actual) {
                        return Err(format!(
                            "Field '{}' of '{}' expects {:?}, got {:?}",
                            field_name, struct_name, expected, actual
                        ));
                    }
                }

                Ok(Type::Named(struct_name.clone()))
            }
        }
    }

    fn check_arithmetic_types(
        &self,
        left: &Type,
        right: &Type,
        op: BinaryOp,
    ) -> Result<Type, String> {
        match (left, right) {
            (Type::Int, Type::Int) => Ok(Type::Int),
            (Type::Float, Type::Float) => Ok(Type::Float),
            (Type::Int, Type::Float) | (Type::Float, Type::Int) => Ok(Type::Float),
            _ => Err(format!(
                "Cannot apply {:?} to types {:?} and {:?}",
                op, left, right
            )),
        }
    }

    fn check_equality_types(&self, left: &Type, right: &Type) -> Result<Type, String> {
        if matches!(left, Type::Qubit | Type::Qreg(_))
            || matches!(right, Type::Qubit | Type::Qreg(_))
        {
            return Err("Qubits cannot be compared; measure them first".to_string());
        }
        if self.are_types_compatible(left, right) || self.are_types_compatible(right, left) {
            Ok(Type::Bool)
        } else {
            Err(format!(
                "Cannot compare types {:?} and {:?} for equality",
                left, right
            ))
        }
    }

    fn check_relational_types(&self, left: &Type, right: &Type) -> Result<Type, String> {
        match (left, right) {
            (Type::Int, Type::Int)
            | (Type::Float, Type::Float)
            | (Type::Int, Type::Float)
            | (Type::Float, Type::Int) => Ok(Type::Bool),
            _ => Err(format!(
                "Cannot compare types {:?} and {:?} relationally",
                left, right
            )),
        }
    }

    fn check_logical_types(&self, left: &Type, right: &Type) -> Result<Type, String> {
        match (left, right) {
            (Type::Bool, Type::Bool) => Ok(Type::Bool),
            _ => Err(format!(
                "Cannot apply logical operation to types {:?} and {:?}",
                left, right
            )),
        }
    }

    /// Can a value of type `actual` be stored where `expected` is required?
    fn are_types_compatible(&self, expected: &Type, actual: &Type) -> bool {
        if expected == actual {
            return true;
        }
        match (expected, actual) {
            // Implicit int -> float widening.
            (Type::Float, Type::Int) => true,
            // Integer values (e.g. 0 / 1) may initialize or be compared with a cbit.
            (Type::Cbit, Type::Int) => true,
            (Type::Tuple(a), Type::Tuple(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .zip(b.iter())
                        .all(|(x, y)| self.are_types_compatible(x, y))
            }
            _ => false,
        }
    }

    fn analyze_return_stmt(&mut self, expr: &Option<Expr>, span: &Span) {
        let expected = self.current_return_type.clone().unwrap_or(Type::Unit);
        match expr {
            Some(expr) => {
                if let Ok(actual) = self.analyze_expression(expr, span) {
                    if expected == Type::Unit {
                        self.error(
                            span,
                            "Cannot return a value from a function returning ()",
                            Some("Remove the value or change the return type"),
                        );
                    } else if !self.are_types_compatible(&expected, &actual) {
                        self.error(
                            span,
                            &format!(
                                "Return type mismatch: expected {:?}, found {:?}",
                                expected, actual
                            ),
                            None,
                        );
                    }
                }
            }
            None => {
                if expected != Type::Unit {
                    self.error(
                        span,
                        &format!("Missing return value of type {:?}", expected),
                        None,
                    );
                }
            }
        }
    }

    fn analyze_for_range_stmt(
        &mut self,
        var_name: &str,
        start: &Expr,
        end: &Expr,
        step: &Option<Box<Expr>>,
        body: &Stmt,
        span: &Span,
    ) {
        let mut bounds: Vec<&Expr> = vec![start, end];
        if let Some(step) = step {
            bounds.push(step);
        }
        for bound in bounds {
            if let Ok(ty) = self.analyze_expression(bound, span) {
                if ty != Type::Int {
                    self.error(
                        bound.span(),
                        &format!("range() bounds must be int, found {:?}", ty),
                        None,
                    );
                }
            }
        }

        self.symbol_table.push_scope();
        self.declare_variable(var_name, Type::Int, false, span);

        self.loop_depth += 1;
        self.analyze_scoped(body);
        self.loop_depth -= 1;

        self.symbol_table.pop_scope();
    }

    pub fn get_errors(&self) -> &[SemanticError] {
        &self.errors
    }

    pub fn get_warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn get_type_registry(&self) -> &TypeRegistry {
        &self.type_registry
    }
}

/// Source-level name of a gate, for diagnostics.
pub fn gate_name(gate: &Gate) -> &'static str {
    match gate {
        Gate::H => "H",
        Gate::X => "X",
        Gate::Y => "Y",
        Gate::Z => "Z",
        Gate::CNOT => "CNOT",
        Gate::RX(_) => "RX",
        Gate::RY(_) => "RY",
        Gate::RZ(_) => "RZ",
        Gate::T => "T",
        Gate::S => "S",
        Gate::SWAP => "SWAP",
    }
}
