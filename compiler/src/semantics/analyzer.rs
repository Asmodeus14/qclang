// src/semantics/analyzer.rs - type checking and scope analysis
//
// Affine (ownership) rules for quantum values are enforced separately by
// `OwnershipChecker`, which runs after this pass succeeds.
use crate::ast::{
    BinaryOp, Expr, Function, Gate, Param, Program, Span, Stmt, StructDef, Type, UnaryOp,
};
use crate::diagnostic::{closest, plural, some_of, Diagnostic, Phase};
use crate::lexer::{is_gate_name, is_replaceable_gate};
use crate::promise::check_form;
use crate::qir::builder::trial::is_setting;
use crate::semantics::symbols::{Symbol, SymbolTable, TypeRegistry};
use std::collections::{HashMap, HashSet};

#[derive(Debug)]
pub struct SemanticAnalyzer {
    pub symbol_table: SymbolTable,
    pub type_registry: TypeRegistry,
    pub errors: Vec<Diagnostic>,
    pub warnings: Vec<Diagnostic>,
    pub current_function: Option<String>,
    pub current_return_type: Option<Type>,
    pub loop_depth: usize,
    /// Every call to a user function: caller, callee and where the call is.
    calls: Vec<(String, String, Span)>,
    /// Functions of other files, by the names that this file uses for them.
    externals: Vec<Function>,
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
            externals: Vec::new(),
        }
    }

    /// The functions of other files that the program can call, such as `states::ghz3`. Their types
    /// have to be resolved.
    pub fn set_externals(&mut self, functions: Vec<Function>) {
        self.externals = functions;
    }

    pub fn analyze_program(&mut self, program: &Program) -> Result<(), Vec<Diagnostic>> {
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
                        "Functions are pasted in at each call, so a function cannot call itself, directly or through others; use a loop",
                    );
                } else if !done.contains(callee.as_str()) {
                    chain.push((callee, 0));
                }
            }
        }
    }

    fn error(&mut self, span: &Span, message: impl Into<String>, hint: impl Into<String>) {
        self.errors.push(*problem(span, message, hint));
    }

    /// Resolve a type that is written at `span`.
    fn resolve(&self, ty: &Type, span: &Span) -> Checked<Type> {
        self.type_registry.resolve_type(ty).map_err(|unknown| {
            let known = self.type_registry.type_names();
            let hint = match closest(&unknown, known.iter().copied()) {
                Some(name) => format!("Did you mean '{}'?", name),
                None => format!(
                    "Define it with `struct` or `type`, or use one of {}",
                    BUILT_IN
                ),
            };
            problem(span, format!("Unknown type: '{}'", unknown), hint)
        })
    }

    /// What to do about a name that does not exist.
    fn suggest(&self, name: &str, functions: bool, otherwise: &str) -> String {
        let wanted = |symbol: &Symbol| matches!(symbol, Symbol::Function { .. }) == functions;
        match closest(name, self.symbol_table.names(wanted)) {
            Some(similar) => format!("Did you mean '{}'?", similar),
            None => otherwise.to_string(),
        }
    }

    /// What to do about a call of a function that does not exist.
    fn missing_function_hint(&self, name: &str) -> String {
        let is_function = |symbol: &Symbol| matches!(symbol, Symbol::Function { .. });
        let functions = self.symbol_table.names(is_function);
        // For `CCX`, this is also the function `ccx` that has replaced the gate.
        if let Some(same) = functions.iter().find(|f| f.eq_ignore_ascii_case(name)) {
            return format!("Did you mean '{}'?", same);
        }
        // `ghz3` instead of `states::ghz3`.
        let external = |f: &&&str| match f.rsplit_once("::") {
            Some((_, function)) => function.eq_ignore_ascii_case(name),
            None => false,
        };
        if let Some(external) = functions.iter().filter(external).min() {
            return format!("Did you mean '{}'?", external);
        }
        // Names from other tools. For most of them, the nearest gate would be a wrong one.
        let missing = |instead: &str| format!("QCLang has no {} gate yet{}", name, instead);
        match name.to_lowercase().as_str() {
            "cx" => "Did you mean 'CNOT'?".to_string(),
            "toffoli" | "ccnot" => "Did you mean 'CCX'?".to_string(),
            "fredkin" => "Did you mean 'CSWAP'?".to_string(),
            "u1" | "phase" => "Did you mean 'P'?".to_string(),
            "cu1" | "cphase" => "Did you mean 'CP'?".to_string(),
            "sxdg" => missing(". Write `SX(q); X(q);`"),
            "cs" => missing(". Write `CP(1.5707963267948966, a, b);`"),
            "csdg" => missing(". Write `CP(-1.5707963267948966, a, b);`"),
            "csx" => missing(". Write `H(b); CP(1.5707963267948966, a, b); H(b);`"),
            "ccz" => "It is a function of the library. Add `import std::gates;` at the top, and write `gates::ccz(a, b, c);`".to_string(),
            "u2" => missing(". Write `U(1.5707963267948966, phi, lambda, q);`"),
            "u3" => "Did you mean 'U'?".to_string(),
            "cu" | "rxx" | "ryy" | "rzz" | "iswap" => missing(""),
            _ => match closest(name, GATES.split(", ")) {
                Some(gate) => format!("Did you mean '{}'?", gate),
                None => {
                    let define = format!("Define it with `fn {}(...)`. Built-in: {}", name, GATES);
                    self.suggest(name, true, &define)
                }
            },
        }
    }

    fn collect_definitions(&mut self, program: &Program) {
        for type_alias in &program.type_aliases {
            if let Err(e) = self.resolve(&type_alias.target, &type_alias.span) {
                self.errors.push(*e);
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
                    format!("Type alias '{}' is already defined", type_alias.name),
                    "Choose another name for one of them",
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
                    format!("Struct '{}' is already defined", struct_def.name),
                    "Choose another name for one of them",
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
                    format!("Name '{}' is already defined", struct_def.name),
                    "Choose another name for the struct",
                );
            }
        }

        for struct_def in &program.struct_defs {
            for field in &struct_def.fields {
                if let Err(e) = self.resolve(&field.ty, &field.span) {
                    self.errors.push(*e);
                }
            }
        }

        for function in &program.functions {
            self.collect_function_signature(function);
        }
        for function in &self.externals {
            // No name in the file has a `::`, and no module is imported twice under one name.
            let _ = self.symbol_table.insert(Symbol::Function {
                name: function.name.clone(),
                params: function.params.clone(),
                return_type: function.return_type.clone(),
                defined: true,
            });
        }
    }

    fn collect_function_signature(&mut self, function: &Function) {
        // A call by one of these names always means the built-in operation.
        let reserved = is_gate_name(&function.name) && !is_replaceable_gate(&function.name);
        if reserved || function.name == "measure" {
            self.error(
                &function.span,
                format!(
                    "Function '{}' has the name of a built-in operation",
                    function.name
                ),
                "Gate names are reserved in upper and lower case; rename the function",
            );
        }

        if let Err(e) = self.resolve(&function.return_type, &function.span) {
            self.errors.push(*e);
        }

        for param in &function.params {
            match self.resolve(&param.ty, &param.span) {
                Ok(Type::Qubit | Type::Qreg(_)) => {}
                Ok(ty) if param.inout => {
                    let quantum = self.type_registry.is_quantum_type(&ty) == Ok(true);
                    self.error(
                        &param.span,
                        format!(
                            "`inout` is only for qubits and registers, but '{}' is of type {}",
                            param.name, param.ty
                        ),
                        if quantum {
                            "Pass its qubits one by one, each with `inout`"
                        } else {
                            "Remove `inout`, and return the new value if the caller needs it"
                        },
                    );
                }
                Ok(_) => {}
                Err(e) => self.errors.push(*e),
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
                format!("Function '{}' is already defined", function.name),
                "Choose another name for one of them",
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
                    format!("Duplicate parameter '{}'", param.name),
                    "Choose another name for one of them",
                );
            }
        }

        for stmt in &function.body {
            self.analyze_statement(stmt);
        }

        if return_type != Type::Unit && !Self::always_returns(&function.body) {
            self.error(
                &function.span,
                format!(
                    "Function '{}' must return a value of type {} on every path",
                    function.name, return_type
                ),
                format!(
                    "Add `return` and a value of type {} at the end of the function",
                    return_type
                ),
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
                        "Use one digit for each qubit and bit, and `name = value` for other parameters",
                    );
                    continue;
                };
                if promise.values[..i]
                    .iter()
                    .any(|(other, _, _)| other == name)
                {
                    self.error(
                        span,
                        format!("'{}' is given twice", name),
                        "Give each parameter one value",
                    );
                }
                if !Self::is_constant(value) {
                    self.error(
                        span,
                        format!(
                            "The value of '{}' is not a plain number, bool or string",
                            name
                        ),
                        "Write the value itself; arithmetic such as `3.14159 / 2` is allowed",
                    );
                    continue;
                }
                let Ok(actual) = self.analyze_expression(value) else {
                    continue;
                };
                let expected = self.type_registry.resolve_type(&param.ty);
                if !expected.is_ok_and(|ty| self.are_types_compatible(&ty, &actual)) {
                    self.error(
                        span,
                        format!(
                            "Type mismatch for '{}': expected {}, found {}",
                            name, param.ty, actual
                        ),
                        format!("Write a value of type {}", param.ty),
                    );
                }
            }
        }
        self.errors.extend(check_form(
            function,
            program,
            &self.externals,
            &self.type_registry,
        ));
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
                            "Declare the array without `=` and assign its elements one by one",
                        );
                    }
                } else {
                    self.analyze_let_stmt(name, ty, expr, *mutable, span);
                }
            }

            Stmt::Assign(name, expr, span) => {
                self.analyze_assign_stmt(name, expr, span);
            }

            Stmt::Expr(expr, _) => {
                let _ = self.analyze_expression(expr);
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

            Stmt::If(condition, then_branch, else_branch, _) => {
                self.check_condition(condition, "if");
                self.analyze_scoped(then_branch);
                if let Some(else_branch) = else_branch {
                    self.analyze_scoped(else_branch);
                }
            }

            Stmt::While(condition, body, _) => {
                self.check_condition(condition, "while");
                self.loop_depth += 1;
                self.analyze_scoped(body);
                self.loop_depth -= 1;
            }

            Stmt::ForRange(var_name, start, end, step, body, span)
            | Stmt::QForRange(var_name, start, end, step, body, span) => {
                self.analyze_for_range_stmt(var_name, start, end, step, body, span);
            }

            Stmt::QIf(condition, then_branch, else_branch, _) => {
                let _ = self.analyze_expression(condition);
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
                        "Remove it, or put it inside a `for` or `while` loop",
                    );
                }
            }

            Stmt::Continue(span) => {
                if self.loop_depth == 0 {
                    self.error(
                        span,
                        "Continue statement outside loop",
                        "Remove it, or put it inside a `for` or `while` loop",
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

    fn check_condition(&mut self, condition: &Expr, keyword: &str) {
        if let Ok(ty) = self.analyze_expression(condition) {
            if ty != Type::Bool {
                self.error(
                    condition.span(),
                    format!("`{}` condition must be bool, found {}", keyword, ty),
                    "Use a comparison such as `x == 1`",
                );
            }
        }
    }

    fn declare_variable(&mut self, name: &str, ty: Type, mutable: bool, span: &Span) {
        if self.symbol_table.contains(name) {
            self.error(
                span,
                format!("Variable '{}' already defined in this scope", name),
                "Choose another name, or assign to the existing variable with `=`",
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
                "Remove `mut`; gates change the qubits in place",
            );
        }
        if size == 0 {
            self.error(
                span,
                "Quantum register size must be at least 1",
                "Use: qreg name[n] = |0...0>; with n >= 1",
            );
        }

        match expr {
            Expr::LiteralQubit(bit_string, _) => {
                if bit_string.bits.len() != size {
                    self.error(
                        span,
                        format!(
                            "Bit string length {} doesn't match qreg size {}",
                            bit_string.bits.len(),
                            size
                        ),
                        format!("Write one digit per qubit: |{}>", "0".repeat(size.min(64))),
                    );
                }
            }
            // Another register moved in, e.g. the result of a call.
            _ => match self.analyze_expression_type(expr) {
                Ok(Type::Qreg(actual)) if actual == size => {}
                Ok(actual) => self.error(
                    span,
                    format!(
                        "Type mismatch: variable declared as {} but expression has type {}",
                        Type::Qreg(size),
                        actual
                    ),
                    format!(
                        "Write `qreg {}[{}] = |{}>;`",
                        name,
                        size,
                        "0".repeat(size.min(64))
                    ),
                ),
                Err(e) => self.errors.push(*e),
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
                format!("Invalid array element type: {}", e),
                "Array element type must be a valid type",
            );
        }
        if let Ok(true) = self.type_registry.is_quantum_type(element_type) {
            self.error(
                span,
                "Arrays of quantum values are not supported",
                "Use a quantum register: qreg name[n] = |0...0>;",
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
        let resolved_ty = match self.resolve(ty, span) {
            Ok(t) => t,
            Err(e) => return self.errors.push(*e),
        };

        if mutable {
            if let Ok(true) = self.type_registry.is_quantum_type(&resolved_ty) {
                self.error(
                    span,
                    "Quantum types cannot be mutable",
                    "Remove `mut`; gates change the qubit in place",
                );
            }
        }

        if let (Type::Qubit, Expr::LiteralQubit(bits, _)) = (&resolved_ty, expr) {
            if bits.bits.len() != 1 {
                self.error(
                    span,
                    format!(
                        "A single qubit must be initialized with |0> or |1>, found {}",
                        bits
                    ),
                    "Use a register for multiple qubits: qreg q[n] = |...>;",
                );
            }
        }

        match self.analyze_expression_type(expr) {
            Ok(expr_ty) => {
                if !self.are_types_compatible(&resolved_ty, &expr_ty) {
                    self.error(
                        span,
                        format!(
                            "Type mismatch: variable declared as {} but expression has type {}",
                            resolved_ty, expr_ty
                        ),
                        mismatch_hint(&resolved_ty, &expr_ty),
                    );
                }
            }
            Err(e) => self.errors.push(*e),
        }

        self.declare_variable(name, resolved_ty, mutable, span);
    }

    fn analyze_assign_stmt(&mut self, name: &str, expr: &Expr, span: &Span) {
        // The name is the first token of the statement.
        let place = Span {
            end: 0,
            ..span.clone()
        };
        let target = Expr::Variable(name.to_string(), place);
        if let Err(e) = self.check_assignment(&target, &BinaryOp::Assign, expr) {
            self.errors.push(*e);
        }
    }

    /// Check an assignment `lhs <op>= rhs` and return the assigned type.
    fn check_assignment(&mut self, lhs: &Expr, op: &BinaryOp, rhs: &Expr) -> Checked<Type> {
        let root = Self::root_variable(lhs).ok_or_else(|| {
            problem(
                lhs.span(),
                "Left-hand side of an assignment must be a variable, an element or a field",
                "To compare two values, write `==`",
            )
        })?;
        let (root_ty, mutable, _) = self
            .symbol_table
            .lookup_variable(&root)
            .map(|(t, m, d)| (t.clone(), m, d))
            .ok_or_else(|| self.no_variable(&root, lhs.span()))?;

        let target_ty = self.analyze_expression_type(lhs)?;

        if let Ok(true) = self.type_registry.is_quantum_type(&target_ty) {
            return Err(problem(
                lhs.span(),
                format!(
                    "Cannot reassign quantum value '{}': quantum values are affine",
                    root
                ),
                "Apply gates in place instead, as in `H(q);`, or give the new value its own name with `let`",
            ));
        }
        if let Ok(true) = self.type_registry.is_quantum_type(&root_ty) {
            if !matches!(lhs, Expr::Variable(..)) {
                return Err(problem(
                    lhs.span(),
                    format!("Cannot assign into '{}', which holds quantum values", root),
                    "Keep the classical values in a variable of their own",
                ));
            }
        }
        if !mutable {
            return Err(problem(
                lhs.span(),
                format!("Cannot assign to immutable variable '{}'", root),
                format!("Declare it with `let mut {}`", root),
            ));
        }

        let rhs_ty = self.analyze_expression_type(rhs)?;
        match op.compound() {
            None => {
                if !self.are_types_compatible(&target_ty, &rhs_ty) {
                    return Err(problem(
                        rhs.span(),
                        format!(
                            "Type mismatch in assignment: target is {} but expression is {}",
                            target_ty, rhs_ty
                        ),
                        mismatch_hint(&target_ty, &rhs_ty),
                    ));
                }
            }
            Some(arith) => {
                let result = self.check_arithmetic_types(&target_ty, &rhs_ty, arith, rhs.span())?;
                if !self.are_types_compatible(&target_ty, &result) {
                    return Err(problem(
                        rhs.span(),
                        format!(
                            "Compound assignment would change the type of '{}' from {} to {}",
                            root, target_ty, result
                        ),
                        format!("Declare '{}' as {}", root, result),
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

    fn no_variable(&self, name: &str, span: &Span) -> Box<Diagnostic> {
        problem(
            span,
            format!("Variable '{}' not found", name),
            self.suggest(
                name,
                false,
                "Declare it first, as in `let x: int = 0;` or `qubit q = |0>;`",
            ),
        )
    }

    fn analyze_expression(&mut self, expr: &Expr) -> Result<Type, ()> {
        self.analyze_expression_type(expr)
            .map_err(|e| self.errors.push(*e))
    }

    fn analyze_expression_type(&mut self, expr: &Expr) -> Checked<Type> {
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
                    .ok_or_else(|| self.no_variable(name, expr.span()))?;
                self.resolve(ty, expr.span())
            }

            Expr::BinaryOp(left, op, right, _) => match op {
                BinaryOp::Assign
                | BinaryOp::AddAssign
                | BinaryOp::SubAssign
                | BinaryOp::MulAssign
                | BinaryOp::DivAssign => self.check_assignment(left, op, right),
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div => {
                    let (left, right) = self.operand_types(left, right)?;
                    self.check_arithmetic_types(&left, &right, op.clone(), expr.span())
                }
                BinaryOp::Eq | BinaryOp::Neq => {
                    let (left, right) = self.operand_types(left, right)?;
                    self.check_equality_types(&left, &right, expr.span())
                }
                BinaryOp::Lt | BinaryOp::Gt | BinaryOp::Le | BinaryOp::Ge => {
                    let (left, right) = self.operand_types(left, right)?;
                    self.check_relational_types(&left, &right, expr.span())
                }
                BinaryOp::And | BinaryOp::Or | BinaryOp::Xor => {
                    let (left, right) = self.operand_types(left, right)?;
                    self.check_logical_types(&left, &right, expr.span())
                }
                BinaryOp::AndAnd | BinaryOp::OrOr => {
                    let (left_ty, right_ty) = self.operand_types(left, right)?;
                    // Both sides are checked, also one that is never evaluated.
                    let left = check_bool_side(op, "left", left, &left_ty);
                    let right = check_bool_side(op, "right", right, &right_ty);
                    match (left, right) {
                        (Ok(()), Ok(())) => Ok(Type::Bool),
                        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
                        (Err(left), Err(right)) => {
                            self.errors.push(*left);
                            Err(right)
                        }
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
                            Err(problem(
                                expr.span(),
                                format!("Cannot apply negation to type {}", operand_ty),
                                "`-` works on int and float",
                            ))
                        }
                    }
                    UnaryOp::Not => {
                        if matches!(operand_ty, Type::Bool) {
                            Ok(Type::Bool)
                        } else {
                            Err(problem(
                                expr.span(),
                                format!("Cannot apply logical NOT to type {}", operand_ty),
                                "`!` works on bool; for a measured bit write `c == 0`",
                            ))
                        }
                    }
                    _ => Err(problem(
                        expr.span(),
                        "`++` and `--` are not supported",
                        "Write `x += 1` or `x -= 1`",
                    )),
                }
            }

            Expr::Call(name, args, span) => {
                if let Some(caller) = &self.current_function {
                    self.calls
                        .push((caller.clone(), name.clone(), span.clone()));
                }
                let (params, return_type, _) =
                    self.symbol_table.lookup_function(name).ok_or_else(|| {
                        let hint = self.missing_function_hint(name);
                        problem(span, format!("Function '{}' not found", name), hint)
                    })?;

                if args.len() != params.len() {
                    return Err(problem(
                        span,
                        format!(
                            "Function '{}' expects {} arguments, got {}",
                            name,
                            params.len(),
                            args.len()
                        ),
                        format!("Call it as `{}({})`", name, signature(&params)),
                    ));
                }

                for (i, (arg, param)) in args.iter().zip(params.iter()).enumerate() {
                    let arg_ty = self.analyze_expression_type(arg)?;
                    let param_ty = self.resolve(&param.ty, &param.span)?;
                    if !self.are_types_compatible(&param_ty, &arg_ty) {
                        return Err(problem(
                            arg.span(),
                            format!(
                                "Argument {} of '{}' ('{}') expects {}, got {}",
                                i + 1,
                                name,
                                param.name,
                                param_ty,
                                arg_ty
                            ),
                            mismatch_hint(&param_ty, &arg_ty),
                        ));
                    }
                    if param.inout && !arg.is_place() {
                        return Err(problem(
                            arg.span(),
                            format!(
                                "Argument {} of '{}' ('{}') is `inout`, so it has to be a variable",
                                i + 1,
                                name,
                                param.name
                            ),
                            "Store the value in a variable first. After the call, its qubits are still there",
                        ));
                    }
                }

                self.resolve(&return_type, span)
            }

            Expr::Measure(qubit_expr, _) => {
                let qubit_ty = self.analyze_expression_type(qubit_expr)?;
                match qubit_ty {
                    Type::Qubit => Ok(Type::Cbit),
                    Type::Qreg(_) => Err(problem(
                        qubit_expr.span(),
                        "measure() takes a single qubit, not a register",
                        "Measure the qubits one by one, as in `measure(q[i])` in a loop",
                    )),
                    other => Err(problem(
                        qubit_expr.span(),
                        format!("Cannot measure non-qubit type {}", other),
                        "Pass a qubit",
                    )),
                }
            }

            Expr::GateApply(gate, args, span) => {
                let expected_arity = gate.arity();
                if args.len() != expected_arity {
                    let name = gate_name(gate);
                    let qubits = match expected_arity {
                        1 => "q",
                        2 => "a, b",
                        _ => "a, b, c",
                    };
                    return Err(problem(
                        span,
                        format!(
                            "Gate {} expects {}, got {}",
                            name,
                            plural(expected_arity, "qubit argument"),
                            args.len()
                        ),
                        format!("Write `{}({});`", name, qubits),
                    ));
                }

                for (i, angle) in gate.angles().into_iter().enumerate() {
                    let angle_ty = self.analyze_expression_type(angle)?;
                    if matches!(angle_ty, Type::Int | Type::Float) {
                        continue;
                    }
                    let name = gate_name(gate);
                    let (message, hint) = if let Gate::U(..) = **gate {
                        let angle = ["theta", "phi", "lambda"][i];
                        (
                            format!("The angle {angle} of U must be a number, found {angle_ty}"),
                            "The angles come first: `U(theta, phi, lambda, q);`".to_string(),
                        )
                    } else {
                        let qubits = if expected_arity == 1 { "q" } else { "a, b" };
                        (
                            format!("Rotation angle of {name} must be a number, found {angle_ty}"),
                            format!("The angle comes first: `{name}(0.5, {qubits});`"),
                        )
                    };
                    return Err(problem(angle.span(), message, hint));
                }

                let mut first = None;
                for arg in args {
                    let ty = self.analyze_expression_type(arg)?;
                    match ty {
                        Type::Qubit => {}
                        Type::Qreg(_) if expected_arity == 1 => {}
                        Type::Qreg(_) => {
                            return Err(problem(
                                arg.span(),
                                format!(
                                    "Gate {} cannot be applied to a whole register",
                                    gate_name(gate)
                                ),
                                "Pass individual qubits such as q[0]",
                            ))
                        }
                        other => {
                            return Err(problem(
                                arg.span(),
                                format!(
                                    "Gate {} expects qubit operands, found {}",
                                    gate_name(gate),
                                    other
                                ),
                                "Pass a qubit here",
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
                    return Err(problem(
                        index_expr.span(),
                        format!("Array index must be int, got {}", index_ty),
                        "Use a whole number or an int variable",
                    ));
                }
                if let (Expr::LiteralInt(i, _), Type::Qreg(n) | Type::Array(_, n)) =
                    (index_expr.as_ref(), &array_ty)
                {
                    if *i < 0 || *i as usize >= *n {
                        return Err(problem(
                            index_expr.span(),
                            format!("Index {} is out of bounds for size {}", i, n),
                            bounds_hint(*n),
                        ));
                    }
                }

                match array_ty {
                    Type::Array(elem_type, _) => Ok(*elem_type),
                    Type::Qreg(_) => Ok(Type::Qubit),
                    _ => Err(problem(
                        array_expr.span(),
                        format!("Cannot index type {}", array_ty),
                        "Only registers and arrays have elements; for a tuple write `.0`",
                    )),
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
                            .ok_or_else(|| {
                                problem(
                                    base_expr.span(),
                                    format!("'{}' is not a struct", name),
                                    "Only structs and tuples have fields",
                                )
                            })?;

                        for field in &struct_def.fields {
                            if field.name == *field_name {
                                return self.resolve(&field.ty, &field.span);
                            }
                        }

                        Err(problem(
                            expr.span(),
                            format!("Struct '{}' has no field '{}'", name, field_name),
                            fields_hint(&struct_def, field_name),
                        ))
                    }
                    Type::Tuple(types) => {
                        if let Ok(index) = field_name.parse::<usize>() {
                            if index < types.len() {
                                return self.resolve(&types[index], expr.span());
                            }
                        }
                        Err(problem(
                            expr.span(),
                            format!("Invalid tuple field '{}'", field_name),
                            format!(
                                "This tuple has the fields .0 to .{}",
                                types.len().saturating_sub(1)
                            ),
                        ))
                    }
                    _ => Err(problem(
                        expr.span(),
                        format!("Cannot access field '{}' on type {}", field_name, base_ty),
                        "Only structs and tuples have fields",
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
                    .ok_or_else(|| {
                        let names = self.type_registry.struct_defs.keys().map(String::as_str);
                        let hint = match closest(struct_name, names) {
                            Some(name) => format!("Did you mean '{}'?", name),
                            None => format!("Define it first: `struct {} {{ ... }};`", struct_name),
                        };
                        problem(
                            expr.span(),
                            format!("Struct '{}' not defined", struct_name),
                            hint,
                        )
                    })?;

                for struct_field in &struct_def.fields {
                    if !fields
                        .iter()
                        .any(|(field_name, _)| field_name == &struct_field.name)
                    {
                        return Err(problem(
                            expr.span(),
                            format!("Missing field '{}' in struct literal", struct_field.name),
                            format!(
                                "Add `{}:` and a value of type {}",
                                struct_field.name, struct_field.ty
                            ),
                        ));
                    }
                }

                for (field_name, value) in fields {
                    let field = struct_def
                        .fields
                        .iter()
                        .find(|f| &f.name == field_name)
                        .ok_or_else(|| {
                            problem(
                                value.span(),
                                format!("Struct '{}' has no field '{}'", struct_name, field_name),
                                fields_hint(&struct_def, field_name),
                            )
                        })?;
                    let expected = self.resolve(&field.ty, &field.span)?;
                    let actual = self.analyze_expression_type(value)?;
                    if !self.are_types_compatible(&expected, &actual) {
                        return Err(problem(
                            value.span(),
                            format!(
                                "Field '{}' of '{}' expects {}, got {}",
                                field_name, struct_name, expected, actual
                            ),
                            mismatch_hint(&expected, &actual),
                        ));
                    }
                }

                Ok(Type::Named(struct_name.clone()))
            }
        }
    }

    fn operand_types(&mut self, left: &Expr, right: &Expr) -> Checked<(Type, Type)> {
        let left = self.analyze_expression_type(left)?;
        Ok((left, self.analyze_expression_type(right)?))
    }

    fn check_arithmetic_types(
        &self,
        left: &Type,
        right: &Type,
        op: BinaryOp,
        span: &Span,
    ) -> Checked<Type> {
        match (left, right) {
            (Type::Int, Type::Int) => Ok(Type::Int),
            (Type::Float, Type::Float) => Ok(Type::Float),
            (Type::Int, Type::Float) | (Type::Float, Type::Int) => Ok(Type::Float),
            _ => Err(problem(
                span,
                format!("Cannot apply `{}` to types {} and {}", op, left, right),
                "Arithmetic works on int and float",
            )),
        }
    }

    fn check_equality_types(&self, left: &Type, right: &Type, span: &Span) -> Checked<Type> {
        if matches!(left, Type::Qubit | Type::Qreg(_))
            || matches!(right, Type::Qubit | Type::Qreg(_))
        {
            return Err(problem(
                span,
                "Qubits cannot be compared",
                "Measure them first and compare the results, as in `measure(a) == measure(b)`",
            ));
        }
        if self.are_types_compatible(left, right) || self.are_types_compatible(right, left) {
            Ok(Type::Bool)
        } else {
            Err(problem(
                span,
                format!("Cannot compare types {} and {} for equality", left, right),
                "Both sides must have the same type",
            ))
        }
    }

    fn check_relational_types(&self, left: &Type, right: &Type, span: &Span) -> Checked<Type> {
        match (left, right) {
            (Type::Int, Type::Int)
            | (Type::Float, Type::Float)
            | (Type::Int, Type::Float)
            | (Type::Float, Type::Int) => Ok(Type::Bool),
            _ => Err(problem(
                span,
                format!("Cannot compare types {} and {} relationally", left, right),
                "`<`, `>`, `<=` and `>=` work on int and float",
            )),
        }
    }

    fn check_logical_types(&self, left: &Type, right: &Type, span: &Span) -> Checked<Type> {
        match (left, right) {
            (Type::Bool, Type::Bool) => Ok(Type::Bool),
            _ => Err(problem(
                span,
                format!(
                    "Cannot apply logical operation to types {} and {}",
                    left, right
                ),
                "Both sides must be bool; for a measured bit write `c == 1`",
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
                if let Ok(actual) = self.analyze_expression(expr) {
                    if expected == Type::Unit {
                        self.error(
                            span,
                            "Cannot return a value from a function returning ()",
                            "Remove the value or change the return type",
                        );
                    } else if !self.are_types_compatible(&expected, &actual) {
                        self.error(
                            span,
                            format!(
                                "Return type mismatch: expected {}, found {}",
                                expected, actual
                            ),
                            mismatch_hint(&expected, &actual),
                        );
                    }
                }
            }
            None => {
                if expected != Type::Unit {
                    self.error(
                        span,
                        format!("Missing return value of type {}", expected),
                        format!("Write `return` and a value of type {}", expected),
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
            if let Ok(ty) = self.analyze_expression(bound) {
                if ty != Type::Int {
                    self.error(
                        bound.span(),
                        format!("range() bounds must be int, found {}", ty),
                        "Use whole numbers, as in `range(0, 4)`",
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

    pub fn get_errors(&self) -> &[Diagnostic] {
        &self.errors
    }

    pub fn get_warnings(&self) -> &[Diagnostic] {
        &self.warnings
    }

    pub fn get_type_registry(&self) -> &TypeRegistry {
        &self.type_registry
    }
}

/// A type, or what is wrong.
type Checked<T> = Result<T, Box<Diagnostic>>;

const BUILT_IN: &str = "int, float, bool, string, qubit, cbit, qreg[n]";
pub(crate) const GATES: &str = "H, X, Y, Z, S, Sdg, T, Tdg, SX, P, RX, RY, RZ, U, \
     CNOT, CY, CZ, CH, CP, CRX, CRY, CRZ, SWAP, CCX, CSWAP, measure";

fn problem(span: &Span, message: impl Into<String>, hint: impl Into<String>) -> Box<Diagnostic> {
    Box::new(Diagnostic::error(Phase::Analyzer, span, message, hint))
}

/// `&&` and `||` take only bool. `side` is "left" or "right".
fn check_bool_side(op: &BinaryOp, side: &str, expr: &Expr, ty: &Type) -> Checked<()> {
    let text = |other: &str| place_text(expr).unwrap_or_else(|| other.to_string());
    let hint = match ty {
        Type::Bool => return Ok(()),
        Type::Cbit => format!("A measured bit is not a bool. Write `{} == 1`", text("c")),
        Type::Qubit => format!(
            "Measure the qubit and compare the result, as in `measure({}) == 1`",
            text("q")
        ),
        Type::Int | Type::Float => {
            format!("Compare the number, as in `{} != 0`", text("x"))
        }
        _ => "Use a comparison, or a variable of type bool".to_string(),
    };
    let message = format!("The {} side of `{}` must be bool, found {}", side, op, ty);
    Err(problem(expr.span(), message, hint))
}

/// How an expression such as `bits[0]` or `measure(q)` is written, for hints.
fn place_text(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Variable(name, _) => Some(name.clone()),
        Expr::LiteralInt(i, _) => Some(i.to_string()),
        Expr::Index(base, index, _) => {
            Some(format!("{}[{}]", place_text(base)?, place_text(index)?))
        }
        Expr::MemberAccess(base, field, _) => Some(format!("{}.{}", place_text(base)?, field)),
        Expr::Measure(qubit, _) => Some(format!("measure({})", place_text(qubit)?)),
        _ => None,
    }
}

/// How to get from a value of type `found` to one of type `wanted`.
fn mismatch_hint(wanted: &Type, found: &Type) -> String {
    match (wanted, found) {
        (Type::Cbit, Type::Qubit) => "Measure the qubit: `measure(q)`".to_string(),
        (Type::Bool, Type::Cbit) => "Compare the bit: `c == 1`".to_string(),
        (Type::Qubit, Type::Qreg(_)) => "Pick one qubit of the register: `q[0]`".to_string(),
        (Type::Qreg(a), Type::Qreg(b)) => {
            format!("The registers need the same size: {} is not {}", b, a)
        }
        (Type::Int, Type::Float) => "Use a whole number, or make the type float".to_string(),
        _ => format!("Use a value of type {} here, or change the type", wanted),
    }
}

pub(crate) fn bounds_hint(size: usize) -> String {
    match size {
        0 => "It has no elements".to_string(),
        1 => "The only index is 0".to_string(),
        n => format!("Indices go from 0 to {}", n - 1),
    }
}

fn fields_hint(def: &StructDef, name: &str) -> String {
    let fields: Vec<&str> = def.fields.iter().map(|f| f.name.as_str()).collect();
    match closest(name, fields.iter().copied()) {
        Some(field) => format!("Did you mean '{}'?", field),
        None => format!("Its fields are: {}", some_of(&fields)),
    }
}

/// `a: qubit, angle: float`
fn signature(params: &[Param]) -> String {
    let params = params.iter().map(|p| format!("{}: {}", p.name, p.ty));
    params.collect::<Vec<_>>().join(", ")
}

/// Source-level name of a gate, for diagnostics.
pub fn gate_name(gate: &Gate) -> &'static str {
    match gate {
        Gate::H => "H",
        Gate::X => "X",
        Gate::Y => "Y",
        Gate::Z => "Z",
        Gate::S => "S",
        Gate::Sdg => "Sdg",
        Gate::T => "T",
        Gate::Tdg => "Tdg",
        Gate::SX => "SX",
        Gate::P(_) => "P",
        Gate::RX(_) => "RX",
        Gate::RY(_) => "RY",
        Gate::RZ(_) => "RZ",
        Gate::U(..) => "U",
        Gate::CNOT => "CNOT",
        Gate::CY => "CY",
        Gate::CZ => "CZ",
        Gate::CH => "CH",
        Gate::CP(_) => "CP",
        Gate::CRX(_) => "CRX",
        Gate::CRY(_) => "CRY",
        Gate::CRZ(_) => "CRZ",
        Gate::SWAP => "SWAP",
        Gate::CCX => "CCX",
        Gate::CSWAP => "CSWAP",
    }
}
