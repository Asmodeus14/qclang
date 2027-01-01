// parser.rs - COMPLETE FOR PHASE 1.3
use crate::ast::*;
use crate::diagnostic::SourceMap;
use crate::lexer::Token;
use crate::lexer::{is_gate_name, is_replaceable_gate, out_of_range};
use std::fmt;
use std::iter::Peekable;

/// How many blocks, brackets and types can be inside each other. The parser and every later phase
/// follow them with recursion, so without a limit such code would overflow the stack.
pub const MAX_NESTING: usize = 200;

/// How many operators one expression can have. `1 + 1 + 1` is a tree that is as deep as it is long.
pub const MAX_OPERATORS: usize = 1000;

#[derive(Debug, Clone)]
pub struct ParseError {
    pub message: String,
    pub line: usize,
    pub column: usize,
    pub hint: String,
}

#[derive(Debug)]
pub struct Parser<I: Iterator<Item = (Token, usize, usize)> + Clone> {
    tokens: Peekable<I>,
    /// The number of the file, for every [`Span`].
    file: usize,
    pub errors: Vec<ParseError>,
    source: String,
    position: usize,
    type_aliases: std::collections::HashMap<String, Type>,
    struct_defs: std::collections::HashMap<String, StructDef>,
    /// Gates that a function of the program replaces, in lower case.
    replaced_gates: std::collections::HashSet<String>,
    /// When set, `Ident {` is not parsed as a struct literal. Used for
    /// unparenthesised `if`/`while`/`qif` conditions, as in Rust.
    no_struct_literal: bool,
    /// Position of the most recently consumed token, used for EOF errors.
    last_pos: (usize, usize),
    /// How deep the current token is nested, at most [`MAX_NESTING`].
    depth: usize,
    /// Operators so far in the current expression, at most [`MAX_OPERATORS`].
    operators: usize,
    in_expr: bool,
    /// A limit was reached: the rest of the source is skipped, without more errors.
    gave_up: bool,
}

impl<I: Iterator<Item = (Token, usize, usize)> + Clone> Parser<I> {
    pub fn new(tokens: I, source: String, file: usize) -> Self {
        // A function can stand below its first call, so its name has to be known from the start.
        let mut after_fn = false;
        let mut replaced_gates = std::collections::HashSet::new();
        for (token, _, _) in tokens.clone() {
            match &token {
                Token::Ident(name) if after_fn && is_replaceable_gate(name) => {
                    replaced_gates.insert(name.to_lowercase());
                }
                _ => {}
            }
            after_fn = token == Token::KwFn;
        }
        Self {
            tokens: tokens.peekable(),
            file,
            replaced_gates,
            errors: Vec::new(),
            source,
            position: 0,
            type_aliases: std::collections::HashMap::new(),
            struct_defs: std::collections::HashMap::new(),
            no_struct_literal: false,
            last_pos: (1, 1),
            depth: 0,
            operators: 0,
            in_expr: false,
            gave_up: false,
        }
    }

    fn span(&self, line: usize, column: usize, start: usize, end: usize) -> Span {
        Span {
            file: self.file,
            ..Span::new(line, column, start, end)
        }
    }

    pub fn parse_program(&mut self) -> Program {
        let mut imports = Vec::new();
        // Whether something else than an import has been read.
        let mut started = false;
        let mut functions = Vec::new();
        let mut type_aliases = Vec::new();
        let mut struct_defs = Vec::new();

        while self.peek_token().is_some() {
            // Only special here: a variable can also be called `import` or `pub`.
            if self.peek_word("import") {
                match self.parse_import(started) {
                    Some(import) => imports.push(import),
                    None => self.recover_to_next_import(),
                }
                continue;
            }
            started = true;
            let public = self.parse_pub();
            match self.peek_token() {
                Some(Token::KwType) => {
                    if let Some(Stmt::TypeAlias(alias, _)) = self.parse_stmt() {
                        type_aliases.push(alias.clone());
                        self.type_aliases
                            .insert(alias.name.clone(), alias.target.clone());
                    }
                }
                Some(Token::KwStruct) => {
                    if let Some(Stmt::StructDef(struct_def, _)) = self.parse_stmt() {
                        struct_defs.push(struct_def.clone());
                        self.struct_defs.insert(struct_def.name.clone(), struct_def);
                    }
                }
                Some(Token::KwFn) => {
                    if let Some(func) = self.parse_function() {
                        functions.push(Function { public, ..func });
                    } else {
                        self.recover_to_next_function();
                    }
                }
                _ if public => self.recover_to_next_function(),
                _ => {
                    if let Some((token, line, col)) = self.peek_token_with_pos().cloned() {
                        self.add_error(
                            format!(
                                "Expected `import`, `fn`, `struct` or `type` at top level, found '{}'",
                                self.token_to_string(&token)
                            ),
                            line,
                            col,
                            "Statements must appear inside a function body",
                        );
                    }
                    self.next_token();
                    self.recover_to_next_function();
                }
            }
        }

        Program {
            imports,
            functions,
            type_aliases,
            struct_defs,
            source: Some(self.source.clone()),
        }
    }

    /// `import std::states;` or `import "lib/adders.qc" as wide;`
    fn parse_import(&mut self, late: bool) -> Option<Import> {
        self.next_token();
        let start = self.position;
        let (line, column) = self.here();
        let module = match self.peek_token().cloned() {
            Some(Token::StringLiteral(path)) => {
                self.next_token();
                ModulePath::File(path)
            }
            Some(Token::Ident(name)) if name == "std" => {
                self.next_token();
                self.expect_with_hint(
                    &Token::PathSep,
                    "after `std`",
                    Some("Name a module of the library, as in `import std::states;`"),
                )?;
                ModulePath::Std(self.expect_ident("a module of `std`")?)
            }
            found => {
                let (name, found) = match found {
                    Some(Token::Ident(name)) => (name.clone(), format!("found '{}'", name)),
                    Some(other) => (
                        "states".to_string(),
                        format!("found '{}'", self.token_to_string(&other)),
                    ),
                    None => ("states".to_string(), "but reached end of file".to_string()),
                };
                self.add_error(
                    format!("Expected a file or a module of `std` after `import`, {}", found),
                    line,
                    column,
                    format!(
                        "Write `import \"{}.qc\";` for a file, or `import std::{};` for the library",
                        name, name
                    ),
                );
                return None;
            }
        };
        let span = self.span(line, column, start, self.position);
        if let (Some((Token::PathSep, line, column)), ModulePath::Std(module)) =
            (self.peek_token_with_pos().cloned(), &module)
        {
            self.add_error(
                "An import names a module, not a function",
                line,
                column,
                format!(
                    "Write `import std::{};`, and call its functions as `{}::name(...)`",
                    module, module
                ),
            );
            return None;
        }
        let alias = match self.consume_word("as") {
            true => Some(self.expect_ident("the module after `as`")?),
            false => None,
        };
        self.expect(&Token::Semicolon, "after the import")?;
        Some(Import {
            module,
            alias,
            late,
            span,
        })
    }

    /// `pub`, which only goes in front of `fn`.
    fn parse_pub(&mut self) -> bool {
        let (line, column) = self.here();
        if !self.consume_word("pub") {
            return false;
        }
        let (message, hint) = match self.peek_token().cloned() {
            Some(Token::KwFn) => return true,
            Some(Token::KwStruct | Token::KwType) => (
                "Only functions can be `pub`".to_string(),
                "Remove `pub`: a `struct` or `type` can only be used in its own file",
            ),
            Some(token) => (
                format!(
                    "Expected `fn` after `pub`, found '{}'",
                    self.token_to_string(&token)
                ),
                "Write `pub fn` in front of a function that other files may call",
            ),
            None => (
                "Expected `fn` after `pub`, but reached end of file".to_string(),
                "Write `pub fn` in front of a function that other files may call",
            ),
        };
        self.add_error(message, line, column, hint);
        true
    }

    fn parse_function(&mut self) -> Option<Function> {
        let start_pos = self.position;
        let (start_line, start_col) = match self.peek_token_with_pos() {
            Some((_, line, col)) => (*line, *col),
            None => return None,
        };

        self.expect(&Token::KwFn, "function declaration")?;

        let name = self.expect_ident("function name")?;

        self.expect(&Token::ParenOpen, "to open parameters")?;
        let params = self.parse_params();
        self.expect(&Token::ParenClose, "to close parameters")?;

        // A function without `->` returns nothing.
        let return_type = if self.consume_if(&Token::Arrow) {
            self.parse_type()?
        } else {
            Type::Unit
        };

        let mut promises = Vec::new();
        while self.peek_word("given") || self.peek_word("expect") {
            promises.push(self.parse_promise()?);
        }

        self.expect(&Token::BraceOpen, "to open function body")?;

        let body = self.parse_block_statements()?;

        self.expect(&Token::BraceClose, "to close function body")?;

        let end_pos = self.position;
        let span = self.span(start_line, start_col, start_pos, end_pos);

        Some(Function {
            name,
            public: false,
            params,
            return_type,
            promises,
            body,
            span,
        })
    }

    // --------------------------------------------------------------- promises
    //
    // `given`, `expect` and the other words of a promise are only special here.
    // Everywhere else they are ordinary names.

    /// `[given INPUT [, name = value]*] expect [exactly] WHAT`
    fn parse_promise(&mut self) -> Option<Promise> {
        let (line, column) = self.here();
        let start = self.position;
        let mut given = None;
        let mut values = Vec::new();
        if self.consume_word("given") {
            given = self.parse_given(&mut values)?;
            while self.consume_if(&Token::Comma) {
                let name = self.expect_ident("a parameter in `given`")?;
                values.push(self.parse_given_value(name)?);
            }
        }
        if !self.consume_word("expect") {
            return self.promise_error(
                "Expected `expect` after the input",
                "Example: given 00 expect 00: 50%, 11: 50%",
            );
        }
        let exactly = self.consume_word("exactly");
        let expect = self.parse_expect()?;
        Some(Promise {
            given,
            values,
            expect,
            exactly,
            span: self.span(line, column, start, self.position),
        })
    }

    /// The input itself. `None` inside if there is only a `name = value`.
    fn parse_given(&mut self, values: &mut Vec<(String, Expr, Span)>) -> Option<Option<Given>> {
        match self.peek_token().cloned() {
            Some(Token::IntLiteral(_) | Token::LongBits(_) | Token::QubitLiteral(_)) => {
                Some(Some(Given::Digits(self.parse_digits()?)))
            }
            Some(Token::Ident(name)) if name != "expect" => {
                self.next_token();
                if name == "any" && self.peek_token() != Some(&Token::OpAssign) {
                    return Some(Some(Given::Any));
                }
                values.push(self.parse_given_value(name)?);
                Some(None)
            }
            _ => self.promise_error(
                "Expected an input after `given`",
                "Use one digit per qubit, as in `given 00`, or `given any` for every input",
            ),
        }
    }

    /// `= value`, after the name of a classical parameter.
    fn parse_given_value(&mut self, name: String) -> Option<(String, Expr, Span)> {
        let (line, column) = self.last_pos;
        let start = self.position;
        if !self.consume_if(&Token::OpAssign) {
            return self.promise_error(
                &format!("Expected '=' and a value after '{}'", name),
                "Use one digit per qubit, as in `given 00`, `given any` for every input, and `name = value` for other parameters",
            );
        }
        let value = self.parse_additive_expr()?;
        let span = self.span(line, column, start, self.position);
        Some((name, value, span))
    }

    fn parse_expect(&mut self) -> Option<Expect> {
        if self.consume_word("same") {
            if !self.consume_word("as") {
                return self.promise_error(
                    "Expected `as` after `same`",
                    "Write `same as input`, or `same as` and the name of a function",
                );
            }
            let name = self.expect_ident("the function to compare with")?;
            let (line, column) = self.last_pos;
            let start = self.position;
            let name = self.parse_path(name)?;
            return Some(if name == "input" {
                Expect::SameAsInput
            } else {
                Expect::SameAs(name, self.span(line, column, start, self.position))
            });
        }
        let (line, column) = self.here();
        match self.peek_token().cloned() {
            Some(Token::QubitLiteral(ket)) => {
                self.next_token();
                if self.peek_token() == Some(&Token::Colon) {
                    return self.parse_percentages(ket.bits, line, column);
                }
                let one = Decimal {
                    value: 1.0,
                    places: 0,
                };
                self.parse_state(vec![Term {
                    digits: ket.bits,
                    re: one,
                    im: Decimal::default(),
                    span: self.span(line, column, self.position, self.position),
                }])
            }
            Some(token @ (Token::IntLiteral(_) | Token::LongBits(_))) => {
                let text = self.number_text(line, column);
                self.next_token();
                if self.peek_token() == Some(&Token::Colon) {
                    let digits = self.read_digits(&text, line, column)?;
                    return self.parse_percentages(digits, line, column);
                }
                let amplitude = matches!(
                    self.peek_token(),
                    Some(Token::QubitLiteral(_) | Token::OpMul)
                ) || self.peek_word("i");
                if !amplitude {
                    return self.promise_error(
                        &format!("Expected ':' and a percentage after '{}'", text),
                        &format!("For a certain result write `{}: 100%`", text),
                    );
                }
                let number = self.read_number(&token, line, column)?;
                let term = self.finish_term(1.0, Some(number), line, column)?;
                self.parse_state(vec![term])
            }
            Some(Token::FloatLiteral(_) | Token::OpSub | Token::ParenOpen) => {
                self.parse_state(Vec::new())
            }
            Some(Token::Ident(name)) if name == "i" => self.parse_state(Vec::new()),
            _ => self.promise_error(
                "Expected a result after `expect`",
                "Use percentages (`00: 50%, 11: 50%`), a state (`|00> + |11>`), or `same as` and a function or `input`",
            ),
        }
    }

    /// `: 50%, 11: 50%`, after the first label.
    fn parse_percentages(
        &mut self,
        mut digits: Vec<u8>,
        mut line: usize,
        mut column: usize,
    ) -> Option<Expect> {
        let mut list = Vec::new();
        loop {
            self.expect(&Token::Colon, "after the result")?;
            let percent = match self.peek_token() {
                Some(Token::IntLiteral(_) | Token::LongBits(_) | Token::FloatLiteral(_)) => {
                    self.parse_number()?
                }
                _ => {
                    return self
                        .promise_error("Expected a percentage after ':'", "Example: 00: 50%")
                }
            };
            if !self.consume_if(&Token::Percent) {
                return self.promise_error(
                    "Expected '%' after the number",
                    "Write how likely the result is as a percentage, as in `50%`",
                );
            }
            list.push(Percentage {
                digits,
                percent,
                span: self.span(line, column, self.position, self.position),
            });
            if !self.consume_if(&Token::Comma) {
                return Some(Expect::Percent(list));
            }
            (line, column) = self.here();
            digits = self.parse_digits()?;
        }
    }

    /// `|00> + 0.5i|01> - |11>`, possibly after a first term.
    fn parse_state(&mut self, mut terms: Vec<Term>) -> Option<Expect> {
        loop {
            let sign = if self.consume_if(&Token::OpSub) {
                -1.0
            } else if terms.is_empty() || self.consume_if(&Token::OpAdd) {
                1.0
            } else {
                return Some(Expect::State(terms));
            };
            let (line, column) = self.here();
            terms.push(self.finish_term(sign, None, line, column)?);
        }
    }

    /// An amplitude and a ket. The amplitude may have been started already.
    fn finish_term(
        &mut self,
        sign: f64,
        started: Option<Decimal>,
        line: usize,
        column: usize,
    ) -> Option<Term> {
        let (mut re, mut im) = (Decimal::default(), Decimal::default());
        if started.is_none() && self.consume_if(&Token::ParenOpen) {
            let mut inner = if self.consume_if(&Token::OpSub) {
                -1.0
            } else {
                1.0
            };
            loop {
                self.add_part(inner, None, &mut re, &mut im)?;
                inner = if self.consume_if(&Token::OpAdd) {
                    1.0
                } else if self.consume_if(&Token::OpSub) {
                    -1.0
                } else {
                    break;
                };
            }
            self.expect(&Token::ParenClose, "after the amplitude")?;
        } else if started.is_none() && matches!(self.peek_token(), Some(Token::QubitLiteral(_))) {
            re.value = 1.0;
        } else {
            self.add_part(1.0, started, &mut re, &mut im)?;
        }
        re.value *= sign;
        im.value *= sign;
        self.consume_if(&Token::OpMul);
        match self.peek_token().cloned() {
            Some(Token::QubitLiteral(ket)) => {
                self.next_token();
                Some(Term {
                    digits: ket.bits,
                    re,
                    im,
                    span: self.span(line, column, self.position, self.position),
                })
            }
            _ => self.promise_error(
                "Expected a basis state such as `|01>`",
                "Example: |00> + |11>, or 0.6|0> + 0.8i|1>",
            ),
        }
    }

    /// `0.5`, `0.5i` or `i`, added to an amplitude.
    fn add_part(
        &mut self,
        sign: f64,
        number: Option<Decimal>,
        re: &mut Decimal,
        im: &mut Decimal,
    ) -> Option<()> {
        let number = match number {
            Some(number) => number,
            None if self.peek_word("i") => Decimal {
                value: 1.0,
                places: 0,
            },
            None => match self.peek_token() {
                Some(Token::IntLiteral(_) | Token::LongBits(_) | Token::FloatLiteral(_)) => {
                    self.parse_number()?
                }
                _ => {
                    return self.promise_error(
                        "Expected an amplitude or a basis state",
                        "Example: |00> + |11>, or 0.6|0> + 0.8i|1>",
                    )
                }
            },
        };
        let part = if self.consume_word("i") { im } else { re };
        part.value += sign * number.value;
        part.places = part.places.max(number.places);
        Some(())
    }

    /// A number together with how precisely it was written.
    fn parse_number(&mut self) -> Option<Decimal> {
        let (token, line, column) = self.next_token()?;
        self.read_number(&token, line, column)
    }

    fn read_number(&mut self, token: &Token, line: usize, column: usize) -> Option<Decimal> {
        let text = self.number_text(line, column);
        match token {
            Token::IntLiteral(_) | Token::FloatLiteral(_) => Some(Decimal {
                value: text.parse().ok()?,
                places: text.split_once('.').map_or(0, |(_, places)| places.len()),
            }),
            Token::LongBits(_) => self.out_of_range(line, column),
            _ => None,
        }
    }

    fn out_of_range<T>(&mut self, line: usize, column: usize) -> Option<T> {
        let (message, hint) = out_of_range(&self.number_text(line, column));
        self.add_error(message, line, column, hint);
        None
    }

    /// Digits for qubits and bits: `010` or `|010>`.
    fn parse_digits(&mut self) -> Option<Vec<u8>> {
        let (line, column) = self.here();
        match self.peek_token().cloned() {
            Some(Token::QubitLiteral(digits) | Token::LongBits(digits)) => {
                self.next_token();
                Some(digits.bits)
            }
            Some(Token::IntLiteral(_)) => {
                self.next_token();
                let text = self.number_text(line, column);
                self.read_digits(&text, line, column)
            }
            _ => self.promise_error("Expected digits such as `00`", "Use one digit per qubit"),
        }
    }

    fn read_digits(&mut self, text: &str, line: usize, column: usize) -> Option<Vec<u8>> {
        if text.bytes().all(|b| b == b'0' || b == b'1') {
            return Some(text.bytes().map(|b| b - b'0').collect());
        }
        self.add_error(
            format!("'{}' has digits other than 0 and 1", text),
            line,
            column,
            "Use one digit, 0 or 1, per qubit",
        );
        None
    }

    /// The number at a position, as written: the token `00` is just 0.
    fn number_text(&self, line: usize, column: usize) -> String {
        let text = self.source.split('\n').nth(line - 1).unwrap_or("");
        text.chars()
            .skip(column - 1)
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect()
    }

    fn here(&mut self) -> (usize, usize) {
        match self.peek_token_with_pos() {
            Some((_, line, column)) => (*line, *column),
            None => self.gap(),
        }
    }

    fn peek_word(&mut self, word: &str) -> bool {
        matches!(self.peek_token(), Some(Token::Ident(name)) if name == word)
    }

    fn consume_word(&mut self, word: &str) -> bool {
        let found = self.peek_word(word);
        if found {
            self.next_token();
        }
        found
    }

    fn promise_error<T>(&mut self, message: &str, hint: &str) -> Option<T> {
        let (line, column) = self.here();
        let found = match self.peek_token().cloned() {
            Some(token) => format!("found '{}'", self.token_to_string(&token)),
            None => "but reached end of file".to_string(),
        };
        self.add_error(format!("{}, {}", message, found), line, column, hint);
        None
    }

    fn parse_params(&mut self) -> Vec<Param> {
        let mut params = Vec::new();

        if self.peek_token() == Some(&Token::ParenClose) {
            return params;
        }

        while let Some((_, param_line, param_col)) = self.peek_token_with_pos().cloned() {
            let param_start = self.position;

            let mutable = self.consume_if(&Token::KwMut);

            // Only special in front of another name, so a parameter can also be called `inout`.
            let word = !self.peek_is_type() && self.consume_word("inout");
            let is_name = matches!(
                self.peek_token(),
                Some(Token::Colon | Token::Comma | Token::ParenClose) | None
            );
            let inout = word && !is_name;
            if inout && (self.consume_if(&Token::KwMut) || mutable) {
                self.add_error(
                    "A parameter cannot be both `mut` and `inout`",
                    param_line,
                    param_col,
                    "Leave out `mut`: gates can change an `inout` qubit",
                );
            }

            let (name, ty) = if word && is_name {
                self.expect(&Token::Colon, "after parameter name");
                let ty = self.parse_type().unwrap_or(Type::Unit);
                ("inout".to_string(), ty)
            } else if self.peek_is_type() {
                let ty = self.parse_type().unwrap_or(Type::Unit);
                let name = match self.expect_ident("parameter name") {
                    Some(name) => name,
                    None => break,
                };
                (name, ty)
            } else {
                let name = match self.expect_ident("parameter name") {
                    Some(name) => name,
                    None => break,
                };
                self.expect(&Token::Colon, "after parameter name");
                let ty = self.parse_type().unwrap_or(Type::Unit);
                (name, ty)
            };

            let param_span = self.span(param_line, param_col, param_start, self.position);

            params.push(Param {
                name,
                ty,
                mutable,
                inout,
                span: param_span,
            });

            if !self.consume_if(&Token::Comma) {
                break;
            }
        }

        params
    }

    fn parse_type(&mut self) -> Option<Type> {
        self.deeper(Self::parse_type_here)
    }

    fn parse_type_here(&mut self) -> Option<Type> {
        let (token, line, col) = self.next_token()?;

        match token {
            Token::KwInt => Some(Type::Int),
            Token::KwFloat => Some(Type::Float),
            Token::KwBool => Some(Type::Bool),
            Token::KwString => Some(Type::String),
            Token::KwQubit => Some(Type::Qubit),
            Token::KwCbit => Some(Type::Cbit),
            Token::KwQreg => {
                self.expect(&Token::BracketOpen, "to open qreg size")?;
                let size = {
                    let n = self.parse_int_literal()?;
                    n as usize
                };
                self.expect(&Token::BracketClose, "to close qreg size")?;
                Some(Type::Qreg(size))
            }
            Token::ParenOpen => {
                // Check if this is a tuple type or just parentheses
                if self.peek_token() == Some(&Token::ParenClose) {
                    // Empty tuple: () -> unit type
                    self.expect(&Token::ParenClose, "to close empty tuple")?;
                    Some(Type::Unit)
                } else {
                    // Parse first type
                    let first_type = self.parse_type()?;

                    // Check if there's a comma (then it's a tuple)
                    if self.consume_if(&Token::Comma) {
                        let mut types = vec![first_type];

                        // Parse remaining types
                        while self.peek_token() != Some(&Token::ParenClose) {
                            if let Some(ty) = self.parse_type() {
                                types.push(ty);
                            } else {
                                break;
                            }

                            if !self.consume_if(&Token::Comma) {
                                break;
                            }
                        }

                        self.expect(&Token::ParenClose, "to close tuple type")?;
                        Some(Type::Tuple(types))
                    } else {
                        // Just parentheses around a single type
                        self.expect(&Token::ParenClose, "")?;
                        Some(first_type)
                    }
                }
            }
            Token::Ident(name) if self.peek_token() == Some(&Token::PathSep) => {
                self.add_error(
                    format!("Only functions can be used from the module '{}'", name),
                    line,
                    col,
                    "Define the `struct` or `type` in this file",
                );
                self.parse_path(name).map(Type::Named)
            }
            Token::Ident(name) => {
                // Check if this is a type alias
                if let Some(aliased_type) = self.type_aliases.get(&name) {
                    Some(aliased_type.clone())
                } else if self.struct_defs.contains_key(&name) {
                    Some(Type::Named(name))
                } else {
                    // Could be a simple named type
                    Some(Type::Named(name))
                }
            }
            _ => {
                self.add_error(
                    format!(
                        "Expected type, found '{}'",
                        self.token_to_string(&token)
                    ),
                    line,
                    col,
                    "Try: int, float, bool, string, qubit, cbit, qreg[...], (type1, type2, ...), or a type alias",
                );
                None
            }
        }
    }

    fn parse_type_alias_stmt(&mut self) -> Option<Stmt> {
        let start_pos = self.position;
        let (start_line, start_col) = match self.peek_token_with_pos() {
            Some((_, line, col)) => (*line, *col),
            None => return None,
        };

        // Consume the 'type' keyword
        self.expect(&Token::KwType, "")?;

        let name = self.expect_ident("type alias name")?;
        self.expect(&Token::OpAssign, "in type alias")?;

        let target = self.parse_type()?;
        self.expect(&Token::Semicolon, "after type alias")?;

        let span = self.span(start_line, start_col, start_pos, self.position);
        let type_alias = TypeAlias {
            name,
            target,
            span: span.clone(),
        };

        Some(Stmt::TypeAlias(type_alias, span))
    }

    fn parse_struct_def_stmt(&mut self) -> Option<Stmt> {
        let start_pos = self.position;
        let (start_line, start_col) = match self.peek_token_with_pos() {
            Some((_, line, col)) => (*line, *col),
            None => return None,
        };

        // Consume the 'struct' keyword
        self.expect(&Token::KwStruct, "")?;

        let name = self.expect_ident("struct name")?;
        self.expect(&Token::BraceOpen, "to open struct definition")?;

        let mut fields = Vec::new();

        while self.peek_token() != Some(&Token::BraceClose) && self.peek_token().is_some() {
            let (field_line, field_col) = match self.peek_token_with_pos() {
                Some((_, line, col)) => (*line, *col),
                None => break,
            };
            let field_start = self.position;

            let field_name = self.expect_ident("struct field name")?;
            self.expect(&Token::Colon, "after field name")?;
            let field_type = self.parse_type()?;

            self.consume_if(&Token::Comma);

            let field_span = self.span(field_line, field_col, field_start, self.position);
            fields.push(StructField {
                name: field_name,
                ty: field_type,
                span: field_span,
            });
        }

        self.expect(&Token::BraceClose, "to close struct definition")?;
        self.expect(&Token::Semicolon, "after struct definition")?;

        let span = self.span(start_line, start_col, start_pos, self.position);
        let struct_def = StructDef {
            name,
            fields,
            span: span.clone(),
        };

        Some(Stmt::StructDef(struct_def, span))
    }

    fn parse_block_statements(&mut self) -> Option<Vec<Stmt>> {
        let mut stmts = Vec::new();

        while self.peek_token() != Some(&Token::BraceClose) && self.peek_token().is_some() {
            // The block of an `if` or a loop is not another level.
            let stmt = if self.peek_token() == Some(&Token::BraceOpen) {
                self.deeper(Self::parse_stmt)
            } else {
                self.parse_stmt()
            };
            if let Some(stmt) = stmt {
                stmts.push(stmt);
            } else {
                self.recover_in_block();
            }
        }

        Some(stmts)
    }

    fn parse_stmt(&mut self) -> Option<Stmt> {
        if self.peek_token() == Some(&Token::BraceOpen) {
            self.parse_stmt_here()
        } else {
            self.deeper(Self::parse_stmt_here)
        }
    }

    fn parse_stmt_here(&mut self) -> Option<Stmt> {
        let start_pos = self.position;
        let (start_line, start_col) = match self.peek_token_with_pos() {
            Some((_, line, col)) => (*line, *col),
            None => return None,
        };

        let stmt = match self.peek_token() {
            Some(Token::KwLet) => self.parse_let_stmt(),
            Some(Token::KwType) => self.parse_type_alias_stmt(),
            Some(Token::KwStruct) => self.parse_struct_def_stmt(),
            Some(Token::KwInt) => self.parse_old_style_var_decl_stmt(false),
            Some(Token::KwFloat) => self.parse_old_style_var_decl_stmt(false),
            Some(Token::KwBool) => self.parse_old_style_var_decl_stmt(false),
            Some(Token::KwString) => self.parse_old_style_var_decl_stmt(false),
            Some(Token::KwQubit) => self.parse_old_style_var_decl_stmt(false),
            Some(Token::KwCbit) => self.parse_old_style_var_decl_stmt(false),
            Some(Token::KwQreg) => self.parse_qreg_stmt(),
            Some(Token::KwIf) => self.parse_if_stmt(),
            Some(Token::KwWhile) => self.parse_while_stmt(),
            Some(Token::KwFor) => self.parse_for_range_stmt(),
            Some(Token::KwBreak) => self.parse_break_stmt(),
            Some(Token::KwContinue) => self.parse_continue_stmt(),
            Some(Token::KwReturn) => self.parse_return_stmt(),
            Some(Token::KwQIf) => self.parse_qif_stmt(),
            Some(Token::KwQFor) => self.parse_qfor_range_stmt(),
            Some(Token::BraceOpen) => self.parse_block_stmt(),
            Some(Token::KwMut) => self.parse_mut_var_decl_stmt(),

            // Check if identifier is a type alias or struct name
            Some(Token::Ident(ref name)) => {
                let name_clone = name.clone();
                // `states::f(q);` is a call, also if there is a type called `states`.
                let mut next = self.tokens.clone().skip(1);
                let is_path = matches!(next.next(), Some((Token::PathSep, _, _)));
                if !is_path
                    && (self.type_aliases.contains_key(&name_clone)
                        || self.struct_defs.contains_key(&name_clone))
                {
                    self.parse_old_style_var_decl_stmt(false)
                } else {
                    self.parse_expr_stmt()
                }
            }

            // Check if '(' starts a tuple type
            Some(Token::ParenOpen) => {
                // We need to check if this is a tuple type without consuming tokens
                let saved_tokens = self.tokens.clone();
                let saved_position = self.position;

                let mut temp_parser = Parser {
                    tokens: saved_tokens,
                    file: self.file,
                    errors: Vec::new(),
                    source: self.source.clone(),
                    position: saved_position,
                    type_aliases: self.type_aliases.clone(),
                    struct_defs: self.struct_defs.clone(),
                    replaced_gates: self.replaced_gates.clone(),
                    no_struct_literal: self.no_struct_literal,
                    last_pos: self.last_pos,
                    depth: self.depth,
                    operators: self.operators,
                    in_expr: self.in_expr,
                    gave_up: false,
                };

                if temp_parser.parse_type().is_some() {
                    if let Some(Token::Ident(_)) = temp_parser.peek_token() {
                        self.parse_old_style_var_decl_stmt(false)
                    } else {
                        self.parse_expr_stmt()
                    }
                } else {
                    self.parse_expr_stmt()
                }
            }

            _ => self.parse_expr_stmt(),
        };

        if let Some(stmt) = stmt {
            let span = self.span(start_line, start_col, start_pos, self.position);
            Some(self.add_span_to_stmt(stmt, span))
        } else {
            None
        }
    }

    fn parse_mut_var_decl_stmt(&mut self) -> Option<Stmt> {
        let peek_result = self.peek_token_with_pos().cloned();
        let (_, line, col) = match peek_result {
            Some((token, l, c)) => (token, l, c),
            None => return None,
        };

        self.expect(&Token::KwMut, "")?;

        let ty = self.parse_type()?;

        match ty {
            Type::Qubit | Type::Qreg(_) => {
                self.add_error(
                    format!("Quantum type {} cannot be mutable", ty),
                    line,
                    col,
                    "Remove `mut`; gates change the qubit in place",
                );
                return None;
            }
            _ => {}
        }

        let name = self.expect_ident("variable name")?;

        let (actual_ty, array_size) = if self.consume_if(&Token::BracketOpen) {
            let size = {
                let n = self.parse_int_literal()?;
                n as usize
            };
            self.expect(&Token::BracketClose, "to close array size")?;

            match ty {
                Type::Cbit => (Type::Array(Box::new(Type::Cbit), size), Some(size)),
                Type::Int => (Type::Array(Box::new(Type::Int), size), Some(size)),
                Type::Float => (Type::Array(Box::new(Type::Float), size), Some(size)),
                Type::Bool => (Type::Array(Box::new(Type::Bool), size), Some(size)),
                Type::String => (Type::Array(Box::new(Type::String), size), Some(size)),
                _ => {
                    self.add_error(
                        format!("Arrays of type {} are not supported", ty),
                        line,
                        col,
                        "Use a register for qubits: `qreg q[2] = |00>;`. Arrays can hold cbit, int, float, bool and string",
                    );
                    return None;
                }
            }
        } else {
            (ty, None)
        };

        if !self.consume_if(&Token::OpAssign) {
            self.expect(&Token::Semicolon, "after variable declaration")?;

            let default_expr = if let Some(_size) = array_size {
                let expr_span = self.span(line, col, self.position, self.position);
                Expr::LiteralInt(0, expr_span)
            } else {
                let expr_span = self.span(line, col, self.position, self.position);
                match actual_ty {
                    Type::Int => Expr::LiteralInt(0, expr_span),
                    Type::Float => Expr::LiteralFloat(0.0, expr_span),
                    Type::Bool => Expr::LiteralBool(false, expr_span),
                    Type::String => Expr::LiteralString("".to_string(), expr_span),
                    Type::Cbit => Expr::LiteralInt(0, expr_span),
                    Type::Qubit => {
                        self.add_error(
                            "Qubit must be initialized with |0> or |1>",
                            line,
                            col,
                            "Use: qubit q = |0>; or qubit q = |1>;",
                        );
                        return None;
                    }
                    _ => Expr::LiteralInt(0, expr_span),
                }
            };

            return Some(Stmt::Let(
                name,
                actual_ty,
                default_expr,
                true,
                self.span(line, col, self.position, self.position),
            ));
        }

        let expr = self.parse_expr()?;
        self.expect(&Token::Semicolon, "after variable initialization")?;

        Some(Stmt::Let(
            name,
            actual_ty,
            expr,
            true,
            self.span(line, col, self.position, self.position),
        ))
    }

    fn parse_old_style_var_decl_stmt(&mut self, mutable: bool) -> Option<Stmt> {
        let start_pos = self.position;
        let (start_line, start_col) = match self.peek_token_with_pos() {
            Some((_, line, col)) => (*line, *col),
            None => return None,
        };

        let ty = match self.parse_type() {
            Some(ty) => ty,
            None => {
                self.add_error(
                    "Expected type in variable declaration",
                    start_line,
                    start_col,
                    "Try: int, float, bool, string, qubit, cbit, qreg[...], (type1, type2, ...), or a type alias",
                );
                return None;
            }
        };

        let name = self.expect_ident("variable name")?;

        let (actual_ty, array_size) = if self.consume_if(&Token::BracketOpen) {
            let size = {
                let n = self.parse_int_literal()?;
                n as usize
            };
            self.expect(&Token::BracketClose, "to close array size")?;

            match &ty {
                Type::Cbit => (Type::Array(Box::new(Type::Cbit), size), Some(size)),
                Type::Int => (Type::Array(Box::new(Type::Int), size), Some(size)),
                Type::Float => (Type::Array(Box::new(Type::Float), size), Some(size)),
                Type::Bool => (Type::Array(Box::new(Type::Bool), size), Some(size)),
                Type::String => (Type::Array(Box::new(Type::String), size), Some(size)),
                Type::Named(alias_name) => {
                    if let Some(aliased_type) = self.type_aliases.get(alias_name) {
                        match aliased_type {
                            Type::Cbit => (Type::Array(Box::new(Type::Cbit), size), Some(size)),
                            Type::Int => (Type::Array(Box::new(Type::Int), size), Some(size)),
                            Type::Float => (Type::Array(Box::new(Type::Float), size), Some(size)),
                            Type::Bool => (Type::Array(Box::new(Type::Bool), size), Some(size)),
                            Type::String => (Type::Array(Box::new(Type::String), size), Some(size)),
                            _ => {
                                self.add_error(
                                    format!("Arrays of type '{}' are not supported", alias_name),
                                    start_line,
                                    start_col,
                                    "Use a register for qubits: `qreg q[2] = |00>;`. Arrays can hold cbit, int, float, bool and string",
                                );
                                return None;
                            }
                        }
                    } else {
                        self.add_error(
                            format!("Arrays of type '{}' are not supported", alias_name),
                            start_line,
                            start_col,
                            "Use a register for qubits: `qreg q[2] = |00>;`. Arrays can hold cbit, int, float, bool and string",
                        );
                        return None;
                    }
                }
                _ => {
                    self.add_error(
                        format!("Arrays of type {} are not supported", ty),
                        start_line,
                        start_col,
                        "Use a register for qubits: `qreg q[2] = |00>;`. Arrays can hold cbit, int, float, bool and string",
                    );
                    return None;
                }
            }
        } else {
            (ty, None)
        };

        if !self.consume_if(&Token::OpAssign) {
            self.expect(&Token::Semicolon, "after variable declaration")?;

            let default_expr = if let Some(_size) = array_size {
                let expr_span = self.span(start_line, start_col, self.position, self.position);
                Expr::LiteralInt(0, expr_span)
            } else {
                let expr_span = self.span(start_line, start_col, self.position, self.position);
                match &actual_ty {
                    Type::Int => Expr::LiteralInt(0, expr_span),
                    Type::Float => Expr::LiteralFloat(0.0, expr_span),
                    Type::Bool => Expr::LiteralBool(false, expr_span),
                    Type::String => Expr::LiteralString("".to_string(), expr_span),
                    Type::Cbit => Expr::LiteralInt(0, expr_span),
                    Type::Qubit => {
                        self.add_error(
                            "Qubit must be initialized with |0> or |1>",
                            start_line,
                            start_col,
                            "Use: qubit q = |0>; or qubit q = |1>;",
                        );
                        return None;
                    }
                    Type::Qreg(size) => {
                        let bits = vec![0; *size];
                        let bit_string = BitString::new(bits, Span::default());
                        Expr::LiteralQubit(bit_string, expr_span)
                    }
                    Type::Named(_) => Expr::LiteralInt(0, expr_span),
                    Type::Tuple(_) => Expr::LiteralInt(0, expr_span),
                    Type::Unit => Expr::LiteralInt(0, expr_span),
                    _ => Expr::LiteralInt(0, expr_span),
                }
            };

            return Some(Stmt::Let(
                name,
                actual_ty,
                default_expr,
                mutable,
                self.span(start_line, start_col, start_pos, self.position),
            ));
        }

        let expr = self.parse_expr()?;
        self.expect(&Token::Semicolon, "after variable initialization")?;

        Some(Stmt::Let(
            name,
            actual_ty,
            expr,
            mutable,
            self.span(start_line, start_col, start_pos, self.position),
        ))
    }

    fn parse_qreg_stmt(&mut self) -> Option<Stmt> {
        let peek_result = self.peek_token_with_pos().cloned();
        let (_, line, col) = match peek_result {
            Some((token, l, c)) => (token, l, c),
            None => return None,
        };

        self.expect(&Token::KwQreg, "")?;

        let name = self.expect_ident("qreg name")?;

        self.expect(&Token::BracketOpen, "to open qreg size")?;
        let size = {
            let n = self.parse_int_literal()?;
            n as usize
        };
        self.expect(&Token::BracketClose, "to close qreg size")?;

        self.expect(&Token::OpAssign, "for qreg")?;

        let (bits, bits_line, bits_col) = match self.next_token()? {
            (Token::QubitLiteral(bits), l, c) => (bits, l, c),
            _ => {
                self.add_error(
                    "Expected bit string literal for qreg initialization",
                    line,
                    col,
                    "Example: |000>",
                );
                return None;
            }
        };

        if bits.bits.len() != size {
            self.add_error(
                format!(
                    "Bit string length {} doesn't match qreg size {}",
                    bits.bits.len(),
                    size
                ),
                bits_line,
                bits_col,
                format!("Write one digit per qubit: |{}>", "0".repeat(size.min(64))),
            );
            return None;
        }

        self.expect(&Token::Semicolon, "after qreg declaration")?;

        let bits_span = self.span(bits_line, bits_col, self.position, self.position);
        let bit_string = BitString::new(bits.bits.clone(), bits_span);

        Some(Stmt::Let(
            name,
            Type::Qreg(size),
            Expr::LiteralQubit(
                bit_string,
                self.span(line, col, self.position, self.position),
            ),
            false,
            self.span(line, col, self.position, self.position),
        ))
    }

    fn parse_let_stmt(&mut self) -> Option<Stmt> {
        let peek_result = self.peek_token_with_pos().cloned();
        let (_, line, col) = match peek_result {
            Some((token, l, c)) => (token, l, c),
            None => return None,
        };

        self.expect(&Token::KwLet, "")?;

        let mutable = self.consume_if(&Token::KwMut);

        // Check if it's a tuple pattern
        if self.peek_token() == Some(&Token::ParenOpen) {
            // Parse tuple pattern: (ident, ident, ...)
            self.next_token(); // Skip '('

            let mut names = Vec::new();
            loop {
                let name = self.expect_ident("tuple pattern element")?;
                names.push(name);

                if !self.consume_if(&Token::Comma) {
                    break;
                }
            }

            self.expect(&Token::ParenClose, "to close tuple pattern")?;
            self.expect(&Token::Colon, "after tuple pattern")?;

            // For now, assume it's a tuple type matching the pattern
            // This is simplified - you'd need proper type checking
            let ty = self.parse_type().unwrap_or(Type::Unit);

            self.expect(&Token::OpAssign, "")?;
            let expr = self.parse_expr()?;

            self.expect(&Token::Semicolon, "after let statement")?;

            // Destructuring has no AST representation yet. Report it instead
            // of silently dropping the bindings.
            let _ = ty;
            self.add_error(
                format!(
                    "Tuple destructuring `let ({}) = ...` is not supported yet",
                    names.join(", ")
                ),
                line,
                col,
                "Bind the tuple to one variable and use `.0`, `.1`, ... to access its elements",
            );
            Some(Stmt::Expr(
                expr,
                self.span(line, col, self.position, self.position),
            ))
        } else {
            // Original single variable parsing
            let name = self.expect_ident("variable name")?;
            self.expect_with_hint(
                &Token::Colon,
                "after variable name",
                Some("Write the type, as in `let r: cbit = measure(q);`"),
            )?;
            let ty = self.parse_type().unwrap_or(Type::Unit);

            if mutable {
                match ty {
                    Type::Qubit | Type::Qreg(_) => {
                        self.add_error(
                            format!("Quantum type {} cannot be mutable", ty),
                            line,
                            col,
                            "Remove `mut`; gates change the qubit in place",
                        );
                        return None;
                    }
                    _ => {}
                }
            }

            self.expect(&Token::OpAssign, "")?;
            let expr = self.parse_expr()?;

            self.expect(&Token::Semicolon, "after let statement")?;

            Some(Stmt::Let(
                name,
                ty,
                expr,
                mutable,
                self.span(line, col, self.position, self.position),
            ))
        }
    }

    fn parse_for_range_stmt(&mut self) -> Option<Stmt> {
        let peek_result = self.peek_token_with_pos().cloned();
        let (_, line, col) = match peek_result {
            Some((token, l, c)) => (token, l, c),
            None => return None,
        };

        self.expect(&Token::KwFor, "")?;

        let var_name = self.expect_ident("loop variable")?;
        self.expect(&Token::KwIn, "after loop variable")?;
        self.expect_with_hint(
            &Token::KwRange,
            "",
            Some("Write `range(start, end)`, as in `range(0, 3)`"),
        )?;

        self.expect(&Token::ParenOpen, "to open range")?;
        let start_expr = self.parse_expr()?;
        self.expect(&Token::Comma, "between range arguments")?;
        let end_expr = self.parse_expr()?;

        let step_expr = if self.consume_if(&Token::Comma) {
            Some(Box::new(self.parse_expr()?))
        } else {
            None
        };

        self.expect(&Token::ParenClose, "to close range")?;
        let body = Box::new(self.parse_stmt()?);

        Some(Stmt::ForRange(
            var_name,
            Box::new(start_expr),
            Box::new(end_expr),
            step_expr,
            body,
            self.span(line, col, self.position, self.position),
        ))
    }

    fn parse_qfor_range_stmt(&mut self) -> Option<Stmt> {
        let peek_result = self.peek_token_with_pos().cloned();
        let (_, line, col) = match peek_result {
            Some((token, l, c)) => (token, l, c),
            None => return None,
        };

        self.expect(&Token::KwQFor, "")?;

        let var_name = self.expect_ident("loop variable")?;
        self.expect(&Token::KwIn, "after loop variable")?;
        self.expect_with_hint(
            &Token::KwRange,
            "",
            Some("Write `range(start, end)`, as in `range(0, 3)`"),
        )?;

        self.expect(&Token::ParenOpen, "to open range")?;
        let start_expr = self.parse_expr()?;
        self.expect(&Token::Comma, "between range arguments")?;
        let end_expr = self.parse_expr()?;

        let step_expr = if self.consume_if(&Token::Comma) {
            Some(Box::new(self.parse_expr()?))
        } else {
            None
        };

        self.expect(&Token::ParenClose, "to close range")?;
        let body = Box::new(self.parse_stmt()?);

        Some(Stmt::QForRange(
            var_name,
            Box::new(start_expr),
            Box::new(end_expr),
            step_expr,
            body,
            self.span(line, col, self.position, self.position),
        ))
    }

    fn parse_break_stmt(&mut self) -> Option<Stmt> {
        let peek_result = self.peek_token_with_pos().cloned();
        let (_, line, col) = match peek_result {
            Some((token, l, c)) => (token, l, c),
            None => return None,
        };

        self.expect(&Token::KwBreak, "")?;
        self.expect(&Token::Semicolon, "after break")?;
        Some(Stmt::Break(self.span(
            line,
            col,
            self.position,
            self.position,
        )))
    }

    fn parse_continue_stmt(&mut self) -> Option<Stmt> {
        let peek_result = self.peek_token_with_pos().cloned();
        let (_, line, col) = match peek_result {
            Some((token, l, c)) => (token, l, c),
            None => return None,
        };

        self.expect(&Token::KwContinue, "")?;
        self.expect(&Token::Semicolon, "after continue")?;
        Some(Stmt::Continue(self.span(
            line,
            col,
            self.position,
            self.position,
        )))
    }

    fn parse_return_stmt(&mut self) -> Option<Stmt> {
        let peek_result = self.peek_token_with_pos().cloned();
        let (_, line, col) = match peek_result {
            Some((token, l, c)) => (token, l, c),
            None => return None,
        };

        self.expect(&Token::KwReturn, "")?;
        let expr = if self.peek_token() != Some(&Token::Semicolon) {
            Some(self.parse_expr()?)
        } else {
            None
        };
        self.expect(&Token::Semicolon, "after return")?;
        Some(Stmt::Return(
            expr,
            self.span(line, col, self.position, self.position),
        ))
    }

    fn parse_if_stmt(&mut self) -> Option<Stmt> {
        let peek_result = self.peek_token_with_pos().cloned();
        let (_, line, col) = match peek_result {
            Some((token, l, c)) => (token, l, c),
            None => return None,
        };

        self.expect(&Token::KwIf, "")?;

        let condition = self.parse_condition()?;

        let then_branch = Box::new(self.parse_stmt()?);
        let else_branch = if self.consume_if(&Token::KwElse) {
            Some(Box::new(self.parse_stmt()?))
        } else {
            None
        };

        Some(Stmt::If(
            condition,
            then_branch,
            else_branch,
            self.span(line, col, self.position, self.position),
        ))
    }

    fn parse_qif_stmt(&mut self) -> Option<Stmt> {
        let peek_result = self.peek_token_with_pos().cloned();
        let (_, line, col) = match peek_result {
            Some((token, l, c)) => (token, l, c),
            None => return None,
        };

        self.expect(&Token::KwQIf, "")?;

        let condition = self.parse_condition()?;

        let then_branch = Box::new(self.parse_stmt()?);
        let else_branch = if self.consume_if(&Token::KwQElse) {
            Some(Box::new(self.parse_stmt()?))
        } else {
            None
        };

        Some(Stmt::QIf(
            Box::new(condition),
            then_branch,
            else_branch,
            self.span(line, col, self.position, self.position),
        ))
    }

    fn parse_while_stmt(&mut self) -> Option<Stmt> {
        let peek_result = self.peek_token_with_pos().cloned();
        let (_, line, col) = match peek_result {
            Some((token, l, c)) => (token, l, c),
            None => return None,
        };

        self.expect(&Token::KwWhile, "")?;
        let condition = self.parse_condition()?;

        let body = Box::new(self.parse_stmt()?);
        Some(Stmt::While(
            condition,
            body,
            self.span(line, col, self.position, self.position),
        ))
    }

    /// Parse an `if`/`while`/`qif` condition. Parentheses are optional (they
    /// are ordinary grouping); a struct literal is not allowed at the top level
    /// so that `if x { ... }` parses `{` as the body.
    fn parse_condition(&mut self) -> Option<Expr> {
        let saved = self.no_struct_literal;
        self.no_struct_literal = true;
        let cond = self.parse_expr();
        self.no_struct_literal = saved;
        cond
    }

    fn parse_block_stmt(&mut self) -> Option<Stmt> {
        let peek_result = self.peek_token_with_pos().cloned();
        let (_, line, col) = match peek_result {
            Some((token, l, c)) => (token, l, c),
            None => return None,
        };

        self.expect(&Token::BraceOpen, "to open block")?;
        let stmts = self.parse_block_statements()?;
        self.expect(&Token::BraceClose, "to close block")?;
        Some(Stmt::Block(
            stmts,
            self.span(line, col, self.position, self.position),
        ))
    }

    fn parse_expr_stmt(&mut self) -> Option<Stmt> {
        let peek_result = self.peek_token_with_pos().cloned();
        let (_, line, col) = match peek_result {
            Some((token, l, c)) => (token, l, c),
            None => return None,
        };

        let expr = self.parse_expr()?;
        self.expect(&Token::Semicolon, "after expression")?;

        if let Expr::BinaryOp(ref lhs, BinaryOp::Assign, ref rhs, _) = &expr {
            if let Expr::Variable(var_name, _) = &**lhs {
                return Some(Stmt::Assign(
                    var_name.clone(),
                    (**rhs).clone(),
                    self.span(line, col, self.position, self.position),
                ));
            }
        }

        Some(Stmt::Expr(
            expr,
            self.span(line, col, self.position, self.position),
        ))
    }

    fn parse_expr(&mut self) -> Option<Expr> {
        let inside = std::mem::replace(&mut self.in_expr, true);
        if !inside {
            self.operators = 0;
        }
        let expr = self.deeper(Self::parse_assignment_expr);
        self.in_expr = inside;
        expr
    }

    fn parse_assignment_expr(&mut self) -> Option<Expr> {
        let start_pos = self.position;
        let (start_line, start_col) = match self.peek_token_with_pos() {
            Some((_, line, col)) => (*line, *col),
            None => return None,
        };

        let lhs = self.parse_lazy_expr(&Token::OpOrOr, BinaryOp::OrOr, |p| {
            p.parse_lazy_expr(&Token::OpAndAnd, BinaryOp::AndAnd, Self::parse_or_expr)
        })?;

        if self.consume_if(&Token::OpAssign) {
            let rhs = self.parse_expr()?;
            let span = self.span(start_line, start_col, start_pos, self.position);
            Some(Expr::BinaryOp(
                Box::new(lhs),
                BinaryOp::Assign,
                Box::new(rhs),
                span,
            ))
        } else if self.consume_if(&Token::OpAddAssign) {
            let rhs = self.parse_expr()?;
            let span = self.span(start_line, start_col, start_pos, self.position);
            Some(Expr::BinaryOp(
                Box::new(lhs),
                BinaryOp::AddAssign,
                Box::new(rhs),
                span,
            ))
        } else if self.consume_if(&Token::OpSubAssign) {
            let rhs = self.parse_expr()?;
            let span = self.span(start_line, start_col, start_pos, self.position);
            Some(Expr::BinaryOp(
                Box::new(lhs),
                BinaryOp::SubAssign,
                Box::new(rhs),
                span,
            ))
        } else if self.consume_if(&Token::OpMulAssign) {
            let rhs = self.parse_expr()?;
            let span = self.span(start_line, start_col, start_pos, self.position);
            Some(Expr::BinaryOp(
                Box::new(lhs),
                BinaryOp::MulAssign,
                Box::new(rhs),
                span,
            ))
        } else if self.consume_if(&Token::OpDivAssign) {
            let rhs = self.parse_expr()?;
            let span = self.span(start_line, start_col, start_pos, self.position);
            Some(Expr::BinaryOp(
                Box::new(lhs),
                BinaryOp::DivAssign,
                Box::new(rhs),
                span,
            ))
        } else {
            Some(lhs)
        }
    }

    /// A chain of `&&` or of `||`, from left to right. `operand` parses what binds more tightly.
    fn parse_lazy_expr(
        &mut self,
        token: &Token,
        op: BinaryOp,
        operand: fn(&mut Self) -> Option<Expr>,
    ) -> Option<Expr> {
        let start_pos = self.position;
        let (start_line, start_col) = match self.peek_token_with_pos() {
            Some((_, line, col)) => (*line, *col),
            None => return None,
        };

        let mut expr = operand(self)?;

        while self.peek_token() == Some(token) {
            let (_, line, col) = self.next_token()?;
            if self.peek_token() == Some(&Token::OpAssign) {
                self.add_error(
                    format!("QCLang has no `{}=`", op),
                    line,
                    col,
                    format!("Write the variable on both sides, as in `a = a {} b`", op),
                );
                return None;
            }
            let rhs = operand(self)?;
            let span = self.span(start_line, start_col, start_pos, self.position);
            self.count_operator()?;
            expr = Expr::BinaryOp(Box::new(expr), op.clone(), Box::new(rhs), span);
        }

        Some(expr)
    }

    fn parse_or_expr(&mut self) -> Option<Expr> {
        let start_pos = self.position;
        let (start_line, start_col) = match self.peek_token_with_pos() {
            Some((_, line, col)) => (*line, *col),
            None => return None,
        };

        let mut expr = self.parse_and_expr()?;

        while self.peek_token() == Some(&Token::OpOr) {
            self.next_token();
            let rhs = self.parse_and_expr()?;
            let span = self.span(start_line, start_col, start_pos, self.position);
            self.count_operator()?;
            expr = Expr::BinaryOp(Box::new(expr), BinaryOp::Or, Box::new(rhs), span);
        }

        Some(expr)
    }

    fn parse_and_expr(&mut self) -> Option<Expr> {
        let start_pos = self.position;
        let (start_line, start_col) = match self.peek_token_with_pos() {
            Some((_, line, col)) => (*line, *col),
            None => return None,
        };

        let mut expr = self.parse_equality_expr()?;

        while self.peek_token() == Some(&Token::OpAnd) {
            self.next_token();
            let rhs = self.parse_equality_expr()?;
            let span = self.span(start_line, start_col, start_pos, self.position);
            self.count_operator()?;
            expr = Expr::BinaryOp(Box::new(expr), BinaryOp::And, Box::new(rhs), span);
        }

        Some(expr)
    }

    fn parse_equality_expr(&mut self) -> Option<Expr> {
        let start_pos = self.position;
        let (start_line, start_col) = match self.peek_token_with_pos() {
            Some((_, line, col)) => (*line, *col),
            None => return None,
        };

        let mut expr = self.parse_relational_expr()?;

        while let Some(op) = self.parse_equality_op() {
            let rhs = self.parse_relational_expr()?;
            let span = self.span(start_line, start_col, start_pos, self.position);
            self.count_operator()?;
            expr = Expr::BinaryOp(Box::new(expr), op, Box::new(rhs), span);
        }

        Some(expr)
    }

    fn parse_equality_op(&mut self) -> Option<BinaryOp> {
        match self.peek_token() {
            Some(Token::OpEq) => {
                self.next_token();
                Some(BinaryOp::Eq)
            }
            Some(Token::OpNeq) => {
                self.next_token();
                Some(BinaryOp::Neq)
            }
            _ => None,
        }
    }

    fn parse_relational_expr(&mut self) -> Option<Expr> {
        let start_pos = self.position;
        let (start_line, start_col) = match self.peek_token_with_pos() {
            Some((_, line, col)) => (*line, *col),
            None => return None,
        };

        let mut expr = self.parse_additive_expr()?;

        while let Some(op) = self.parse_relational_op() {
            let rhs = self.parse_additive_expr()?;
            let span = self.span(start_line, start_col, start_pos, self.position);
            self.count_operator()?;
            expr = Expr::BinaryOp(Box::new(expr), op, Box::new(rhs), span);
        }

        Some(expr)
    }

    fn parse_relational_op(&mut self) -> Option<BinaryOp> {
        match self.peek_token() {
            Some(Token::OpLt) => {
                self.next_token();
                Some(BinaryOp::Lt)
            }
            Some(Token::OpGt) => {
                self.next_token();
                Some(BinaryOp::Gt)
            }
            Some(Token::OpLe) => {
                self.next_token();
                Some(BinaryOp::Le)
            }
            Some(Token::OpGe) => {
                self.next_token();
                Some(BinaryOp::Ge)
            }
            _ => None,
        }
    }

    fn parse_additive_expr(&mut self) -> Option<Expr> {
        let start_pos = self.position;
        let (start_line, start_col) = match self.peek_token_with_pos() {
            Some((_, line, col)) => (*line, *col),
            None => return None,
        };

        let mut expr = self.parse_multiplicative_expr()?;

        while let Some(op) = self.parse_additive_op() {
            let rhs = self.parse_multiplicative_expr()?;
            let span = self.span(start_line, start_col, start_pos, self.position);
            self.count_operator()?;
            expr = Expr::BinaryOp(Box::new(expr), op, Box::new(rhs), span);
        }

        Some(expr)
    }

    fn parse_additive_op(&mut self) -> Option<BinaryOp> {
        match self.peek_token() {
            Some(Token::OpAdd) => {
                self.next_token();
                Some(BinaryOp::Add)
            }
            Some(Token::OpSub) => {
                self.next_token();
                Some(BinaryOp::Sub)
            }
            _ => None,
        }
    }

    fn parse_multiplicative_expr(&mut self) -> Option<Expr> {
        let start_pos = self.position;
        let (start_line, start_col) = match self.peek_token_with_pos() {
            Some((_, line, col)) => (*line, *col),
            None => return None,
        };

        let mut expr = self.parse_unary_expr()?;

        while let Some(op) = self.parse_multiplicative_op() {
            let rhs = self.parse_unary_expr()?;
            let span = self.span(start_line, start_col, start_pos, self.position);
            self.count_operator()?;
            expr = Expr::BinaryOp(Box::new(expr), op, Box::new(rhs), span);
        }

        Some(expr)
    }

    fn parse_multiplicative_op(&mut self) -> Option<BinaryOp> {
        match self.peek_token() {
            Some(Token::OpMul) => {
                self.next_token();
                Some(BinaryOp::Mul)
            }
            Some(Token::OpDiv) => {
                self.next_token();
                Some(BinaryOp::Div)
            }
            _ => None,
        }
    }

    fn parse_unary_expr(&mut self) -> Option<Expr> {
        let start_pos = self.position;
        let (start_line, start_col) = match self.peek_token_with_pos() {
            Some((_, line, col)) => (*line, *col),
            None => return None,
        };

        if let Some(op) = self.parse_unary_op() {
            let expr = self.deeper(Self::parse_unary_expr)?;
            let span = self.span(start_line, start_col, start_pos, self.position);
            Some(Expr::UnaryOp(op, Box::new(expr), span))
        } else {
            self.parse_primary_expr()
        }
    }

    fn parse_unary_op(&mut self) -> Option<UnaryOp> {
        match self.peek_token() {
            Some(Token::OpSub) => {
                self.next_token();
                Some(UnaryOp::Neg)
            }
            Some(Token::OpNot) => {
                self.next_token();
                Some(UnaryOp::Not)
            }
            _ => None,
        }
    }

    fn parse_primary_expr(&mut self) -> Option<Expr> {
        let (token, line, col) = self.next_token()?;

        match token {
            Token::IntLiteral(n) => {
                let span = self.span(line, col, self.position, self.position);
                Some(Expr::LiteralInt(n, span))
            }
            Token::LongBits(_) => self.out_of_range(line, col),
            Token::FloatLiteral(f) => {
                let span = self.span(line, col, self.position, self.position);
                Some(Expr::LiteralFloat(f, span))
            }
            Token::StringLiteral(s) => {
                let span = self.span(line, col, self.position, self.position);
                Some(Expr::LiteralString(s, span))
            }
            Token::QubitLiteral(bits) => {
                let span = self.span(line, col, self.position, self.position);
                Some(Expr::LiteralQubit(bits, span))
            }
            Token::KwTrue => Some(Expr::LiteralBool(
                true,
                self.span(line, col, self.position, self.position),
            )),
            Token::KwFalse => Some(Expr::LiteralBool(
                false,
                self.span(line, col, self.position, self.position),
            )),
            Token::Ident(name) if self.peek_token() == Some(&Token::PathSep) => {
                let start = self.position - 1;
                let name = self.parse_path(name)?;
                self.expect_with_hint(
                    &Token::ParenOpen,
                    &format!("after '{}'", name),
                    Some("Only functions can be used from another module, as in `states::ghz3(q)`"),
                )?;
                let args = self.nested(|p| p.parse_args())?;
                self.expect(&Token::ParenClose, "to close function call")?;
                let span = self.span(line, col, start, self.position);
                Some(Expr::Call(name, args, span))
            }
            Token::Ident(name) => {
                if self.peek_token() == Some(&Token::BraceOpen) && !self.no_struct_literal {
                    self.parse_struct_literal(&name, line, col)
                } else if self.peek_token() == Some(&Token::ParenOpen) {
                    self.next_token();
                    let args = self.nested(|p| p.parse_args())?;
                    self.expect(&Token::ParenClose, "to close function call")?;

                    let span = self.span(line, col, self.position, self.position);

                    if is_gate_name(&name) && !self.replaced_gates.contains(&name.to_lowercase()) {
                        self.parse_gate_application(&name, args, span)
                    } else if name == "measure" {
                        if args.len() == 1 {
                            Some(Expr::Measure(Box::new(args[0].clone()), span))
                        } else {
                            self.add_error(
                                format!("measure expects 1 argument, got {}", args.len()),
                                line,
                                col,
                                "Usage: measure(qubit)",
                            );
                            None
                        }
                    } else {
                        Some(Expr::Call(name, args, span))
                    }
                } else if self.peek_token() == Some(&Token::BracketOpen) {
                    let array_expr =
                        Expr::Variable(name, self.span(line, col, self.position, self.position));
                    self.next_token();
                    let index_expr = self.nested(|p| p.parse_expr())?;
                    self.expect(&Token::BracketClose, "to close array index")?;

                    let span = self.span(line, col, self.position, self.position);
                    Some(Expr::Index(
                        Box::new(array_expr),
                        Box::new(index_expr),
                        span,
                    ))
                } else {
                    let base_expr =
                        Expr::Variable(name, self.span(line, col, self.position, self.position));
                    self.parse_member_access(base_expr, line, col)
                }
            }
            Token::ParenOpen => self.nested(|p| p.parse_paren_expr(line, col)),
            _ => {
                self.add_error(
                    format!(
                        "Expected expression, found '{}'",
                        self.token_to_string(&token)
                    ),
                    line,
                    col,
                    "Expected: number, string, variable, struct literal, or '('",
                );
                None
            }
        }
    }

    /// The rest of a name such as `states::ghz3`, after its first part.
    fn parse_path(&mut self, mut name: String) -> Option<String> {
        while self.consume_if(&Token::PathSep) {
            name += "::";
            name += &self.expect_ident("the function after `::`")?;
        }
        Some(name)
    }

    /// Parse a parenthesised expression or tuple; the opening `(` has been consumed.
    fn parse_paren_expr(&mut self, line: usize, col: usize) -> Option<Expr> {
        let first_expr = self.parse_expr()?;

        if self.consume_if(&Token::Comma) {
            let mut elements = vec![first_expr];

            while self.peek_token() != Some(&Token::ParenClose) {
                if let Some(expr) = self.parse_expr() {
                    elements.push(expr);
                } else {
                    break;
                }

                if !self.consume_if(&Token::Comma) {
                    break;
                }
            }

            self.expect(&Token::ParenClose, "to close tuple")?;
            let span = self.span(line, col, self.position, self.position);
            Some(Expr::Tuple(elements, span))
        } else {
            self.expect(&Token::ParenClose, "")?;
            Some(first_expr)
        }
    }

    /// Run `f` with struct literals re-enabled (inside `(...)`/`[...]`).
    fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = std::mem::replace(&mut self.no_struct_literal, false);
        let result = f(self);
        self.no_struct_literal = saved;
        result
    }

    fn parse_member_access(&mut self, base_expr: Expr, line: usize, col: usize) -> Option<Expr> {
        let mut current_expr = base_expr;

        while self.peek_token() == Some(&Token::Dot) {
            self.next_token(); // Consume the dot
            self.count_operator()?;

            // Get the token after the dot
            let (token, token_line, token_col) = self.next_token()?;

            let field_name = match token {
                Token::IntLiteral(n) => n.to_string(),
                Token::Ident(name) => name,
                _ => {
                    self.add_error(
                        format!(
                            "Expected field name or tuple index after '.', found '{}'",
                            self.token_to_string(&token)
                        ),
                        token_line,
                        token_col,
                        "Use '.field' for struct fields or '.0', .1, etc. for tuple elements",
                    );
                    return None;
                }
            };

            let span = self.span(line, col, self.position, self.position);
            current_expr = Expr::MemberAccess(Box::new(current_expr), field_name, span);
        }

        Some(current_expr)
    }

    fn parse_struct_literal(&mut self, struct_name: &str, line: usize, col: usize) -> Option<Expr> {
        self.expect(&Token::BraceOpen, "to open struct literal")?;

        let mut fields = Vec::new();

        if self.peek_token() != Some(&Token::BraceClose) {
            loop {
                let field_name = self.expect_ident("struct field name")?;
                self.expect(&Token::Colon, "after field name")?;

                let value = self.parse_expr()?;
                fields.push((field_name, value));

                if !self.consume_if(&Token::Comma) {
                    break;
                }

                if self.peek_token() == Some(&Token::BraceClose) {
                    break;
                }
            }
        }

        self.expect(&Token::BraceClose, "to close struct literal")?;

        let span = self.span(line, col, self.position, self.position);
        Some(Expr::StructLiteral(struct_name.to_string(), fields, span))
    }

    fn parse_args(&mut self) -> Option<Vec<Expr>> {
        let mut args = Vec::new();

        if self.peek_token() == Some(&Token::ParenClose) {
            return Some(args);
        }

        while let Some(expr) = self.parse_expr() {
            args.push(expr);

            if !self.consume_if(&Token::Comma) {
                break;
            }
        }

        Some(args)
    }

    fn parse_gate_application(
        &mut self,
        gate_name: &str,
        args: Vec<Expr>,
        span: Span,
    ) -> Option<Expr> {
        let lower = gate_name.to_lowercase();
        // The analyzer would count the qubits only, but here an angle can be missing too.
        let with_angles = match lower.as_str() {
            "p" | "rx" | "ry" | "rz" => Some((2, "angle and qubit", "angle, qubit")),
            "cp" | "crx" | "cry" | "crz" => {
                Some((3, "angle, control and target", "angle, control, target"))
            }
            "u" => Some((
                4,
                "theta, phi, lambda and qubit",
                "theta, phi, lambda, qubit",
            )),
            _ => None,
        };
        if let Some((count, list, usage)) = with_angles {
            if args.len() != count {
                let name = gate_name.to_uppercase();
                self.add_error(
                    format!(
                        "{} gate expects {} arguments ({}), got {}",
                        name,
                        count,
                        list,
                        args.len()
                    ),
                    span.line,
                    span.column,
                    format!("Usage: {}({})", name, usage),
                );
                return None;
            }
        }

        let mut args = args.into_iter();
        let mut angle = || args.next().map(Box::new);
        let gate = match lower.as_str() {
            "h" => Gate::H,
            "x" => Gate::X,
            "y" => Gate::Y,
            "z" => Gate::Z,
            "s" => Gate::S,
            "sdg" => Gate::Sdg,
            "t" => Gate::T,
            "tdg" => Gate::Tdg,
            "sx" => Gate::SX,
            "p" => Gate::P(angle()?),
            "rx" => Gate::RX(angle()?),
            "ry" => Gate::RY(angle()?),
            "rz" => Gate::RZ(angle()?),
            "u" => Gate::U(angle()?, angle()?, angle()?),
            "cnot" => Gate::CNOT,
            "cy" => Gate::CY,
            "cz" => Gate::CZ,
            "ch" => Gate::CH,
            "cp" => Gate::CP(angle()?),
            "crx" => Gate::CRX(angle()?),
            "cry" => Gate::CRY(angle()?),
            "crz" => Gate::CRZ(angle()?),
            "swap" => Gate::SWAP,
            "ccx" => Gate::CCX,
            "cswap" => Gate::CSWAP,
            _ => {
                self.add_error(
                    format!("Unknown gate: '{}'", gate_name),
                    span.line,
                    span.column,
                    format!("Valid gates: {}", crate::semantics::analyzer::GATES),
                );
                return None;
            }
        };
        // The angles come first, and the rest are the qubits.
        Some(Expr::GateApply(Box::new(gate), args.collect(), span))
    }

    fn parse_int_literal(&mut self) -> Option<i64> {
        let (token, line, col) = self.next_token()?;
        match token {
            Token::IntLiteral(n) => Some(n),
            Token::LongBits(_) => self.out_of_range(line, col),
            _ => {
                self.add_error(
                    format!(
                        "Expected integer literal, found '{}'",
                        self.token_to_string(&token)
                    ),
                    line,
                    col,
                    "Example: 42, 0, 100",
                );
                None
            }
        }
    }

    fn peek_is_type(&mut self) -> bool {
        let token = self.peek_token().cloned();

        match token {
            Some(Token::KwInt)
            | Some(Token::KwFloat)
            | Some(Token::KwBool)
            | Some(Token::KwString)
            | Some(Token::KwQubit)
            | Some(Token::KwCbit)
            | Some(Token::KwQreg)
            | Some(Token::ParenOpen) => true,

            Some(Token::Ident(name)) => {
                self.type_aliases.contains_key(&name) || self.struct_defs.contains_key(&name)
            }

            _ => false,
        }
    }

    fn add_error(
        &mut self,
        message: impl Into<String>,
        line: usize,
        column: usize,
        hint: impl Into<String>,
    ) {
        if self.gave_up {
            return;
        }
        self.errors.push(ParseError {
            message: message.into(),
            line,
            column,
            hint: hint.into(),
        });
    }

    /// Parse something that is one level further inside.
    fn deeper<T>(&mut self, parse: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        if self.depth == MAX_NESTING {
            return self.give_up(
                format!("This is nested more than {} levels deep", MAX_NESTING),
                "Move the inner part into a function or a variable of its own",
            );
        }
        self.depth += 1;
        let result = parse(self);
        self.depth -= 1;
        result
    }

    fn count_operator(&mut self) -> Option<()> {
        self.operators += 1;
        if self.operators > MAX_OPERATORS {
            return self.give_up(
                format!("This expression has more than {} operators", MAX_OPERATORS),
                "Use a loop, or split it into several statements",
            );
        }
        Some(())
    }

    /// Report a limit, and nothing after it: the errors that follow would only confuse.
    fn give_up<T>(&mut self, message: String, hint: &str) -> Option<T> {
        let next = self
            .peek_token_with_pos()
            .map(|(_, line, col)| (*line, *col));
        let (line, column) = next.unwrap_or(self.last_pos);
        self.add_error(message, line, column, hint);
        self.gave_up = true;
        while self.next_token().is_some() {}
        None
    }

    /// Right after the last token that was read, where something is missing.
    fn gap(&self) -> (usize, usize) {
        let (line, column) = self.last_pos;
        let column = SourceMap::new(&self.source).column_after(line, column);
        (line, column)
    }

    fn recover_to_next_function(&mut self) {
        // Stop *before* the next top-level item so that it is still parsed.
        // Callers guarantee progress: either the failed item consumed its
        // leading keyword, or the current token is not an item keyword.
        while let Some(token) = self.peek_token() {
            if matches!(token, Token::KwFn | Token::KwStruct | Token::KwType) {
                break;
            }
            self.next_token();
        }
    }

    /// After a mistake in an import: the next line that starts something.
    fn recover_to_next_import(&mut self) {
        while !self.consume_if(&Token::Semicolon) {
            let item = matches!(
                self.peek_token(),
                None | Some(Token::KwFn | Token::KwStruct | Token::KwType)
            );
            if item || self.peek_word("import") || self.peek_word("pub") {
                break;
            }
            self.next_token();
        }
    }

    fn recover_in_block(&mut self) {
        while let Some((token, _, _)) = self.peek_token_with_pos() {
            match token {
                Token::BraceClose
                | Token::KwLet
                | Token::KwInt
                | Token::KwFloat
                | Token::KwBool
                | Token::KwString
                | Token::KwQubit
                | Token::KwCbit
                | Token::KwQreg
                | Token::KwIf
                | Token::KwWhile
                | Token::KwFor
                | Token::KwBreak
                | Token::KwContinue
                | Token::KwReturn
                | Token::KwQIf
                | Token::KwQFor
                | Token::BraceOpen => break,
                _ => {
                    self.next_token();
                }
            }
        }
    }

    /// `context` says where the token belongs, as in "after expression". It can be empty.
    fn expect(&mut self, expected: &Token, context: &str) -> Option<()> {
        self.expect_with_hint(expected, context, None)
    }

    /// Like [`Self::expect`], but `hint` replaces the default "Add '...' here" message.
    fn expect_with_hint(
        &mut self,
        expected: &Token,
        context: &str,
        hint: Option<&str>,
    ) -> Option<()> {
        let context = if context.is_empty() {
            String::new()
        } else {
            format!(" {}", context)
        };
        let peek_result = self.peek_token_with_pos().cloned();
        let hint = hint
            .map(str::to_string)
            .unwrap_or_else(|| format!("Add '{}' here", self.token_to_string(expected)));

        if let Some((token, mut line, mut col)) = peek_result {
            if token == *expected {
                self.next_token();
                Some(())
            } else {
                // What is missing belongs to the line before.
                if line > self.last_pos.0 && self.position > 0 {
                    (line, col) = self.gap();
                }
                self.add_error(
                    format!(
                        "Expected '{}'{}, found '{}'",
                        self.token_to_string(expected),
                        context,
                        self.token_to_string(&token)
                    ),
                    line,
                    col,
                    hint,
                );
                None
            }
        } else {
            let (line, col) = self.gap();
            self.add_error(
                format!(
                    "Expected '{}'{}, but reached end of file",
                    self.token_to_string(expected),
                    context
                ),
                line,
                col,
                hint,
            );
            None
        }
    }

    fn expect_ident(&mut self, context: &str) -> Option<String> {
        if let Some((token, line, col)) = self.next_token() {
            match token {
                Token::Ident(name) => Some(name),
                _ => {
                    self.add_error(
                        format!(
                            "Expected identifier for {}, found '{}'",
                            context,
                            self.token_to_string(&token)
                        ),
                        line,
                        col,
                        "A name starts with a letter and is not a keyword, as in `q` or `result`",
                    );
                    None
                }
            }
        } else {
            let (line, col) = self.gap();
            self.add_error(
                format!(
                    "Expected identifier for {}, but reached end of file",
                    context
                ),
                line,
                col,
                "A name starts with a letter, as in `q` or `result`",
            );
            None
        }
    }

    fn peek_token(&mut self) -> Option<&Token> {
        self.tokens.peek().map(|(token, _, _)| token)
    }

    fn peek_token_with_pos(&mut self) -> Option<&(Token, usize, usize)> {
        self.tokens.peek()
    }

    fn next_token(&mut self) -> Option<(Token, usize, usize)> {
        let (token, line, col) = self.tokens.next()?;
        self.position += 1;
        self.last_pos = (line, col);
        Some((token, line, col))
    }

    fn consume_if(&mut self, expected: &Token) -> bool {
        if self.peek_token() == Some(expected) {
            self.next_token();
            true
        } else {
            false
        }
    }

    fn add_span_to_stmt(&self, stmt: Stmt, span: Span) -> Stmt {
        match stmt {
            Stmt::Expr(expr, _) => Stmt::Expr(expr, span),
            Stmt::Let(name, ty, expr, mutable, _) => Stmt::Let(name, ty, expr, mutable, span),
            Stmt::Assign(name, expr, _) => Stmt::Assign(name, expr, span),
            Stmt::Block(stmts, _) => Stmt::Block(stmts, span),
            Stmt::If(cond, then_stmt, else_stmt, _) => Stmt::If(cond, then_stmt, else_stmt, span),
            Stmt::While(cond, body, _) => Stmt::While(cond, body, span),
            Stmt::ForRange(var, start, end, step, body, _) => {
                Stmt::ForRange(var, start, end, step, body, span)
            }
            Stmt::Return(expr, _) => Stmt::Return(expr, span),
            Stmt::Break(_) => Stmt::Break(span),
            Stmt::Continue(_) => Stmt::Continue(span),
            Stmt::QIf(cond, then_stmt, else_stmt, _) => Stmt::QIf(cond, then_stmt, else_stmt, span),
            Stmt::QForRange(var, start, end, step, body, _) => {
                Stmt::QForRange(var, start, end, step, body, span)
            }
            Stmt::TypeAlias(alias, _) => Stmt::TypeAlias(alias, span),
            Stmt::StructDef(struct_def, _) => Stmt::StructDef(struct_def, span),
        }
    }

    fn token_to_string(&self, token: &Token) -> String {
        match token {
            Token::KwInt => "int".to_string(),
            Token::KwFloat => "float".to_string(),
            Token::KwBool => "bool".to_string(),
            Token::KwString => "string".to_string(),
            Token::KwQubit => "qubit".to_string(),
            Token::KwCbit => "cbit".to_string(),
            Token::KwIf => "if".to_string(),
            Token::KwElse => "else".to_string(),
            Token::KwWhile => "while".to_string(),
            Token::KwFor => "for".to_string(),
            Token::KwBreak => "break".to_string(),
            Token::KwContinue => "continue".to_string(),
            Token::KwReturn => "return".to_string(),
            Token::KwFn => "fn".to_string(),
            Token::KwLet => "let".to_string(),
            Token::KwIn => "in".to_string(),
            Token::KwRange => "range".to_string(),
            Token::KwQIf => "qif".to_string(),
            Token::KwQElse => "qelse".to_string(),
            Token::KwQFor => "qfor".to_string(),
            Token::KwQreg => "qreg".to_string(),
            Token::KwMut => "mut".to_string(),
            Token::KwType => "type".to_string(),
            Token::KwStruct => "struct".to_string(),
            Token::KwTuple => "tuple".to_string(),
            Token::KwTrue => "true".to_string(),
            Token::KwFalse => "false".to_string(),
            Token::IntLiteral(n) => format!("integer {}", n),
            Token::LongBits(digits) => {
                let digits: String = digits.bits.iter().map(u8::to_string).collect();
                format!("integer {digits}")
            }
            Token::FloatLiteral(f) => format!("float {}", f),
            Token::StringLiteral(s) => format!("string \"{}\"", s),
            Token::QubitLiteral(bits) => {
                let s: String = bits
                    .bits
                    .iter()
                    .map(|b| if *b == 0 { '0' } else { '1' })
                    .collect();
                format!("qubit |{}>", s)
            }
            Token::Ident(name) => name.to_string(),
            Token::OpAssign => "=".to_string(),
            Token::OpEq => "==".to_string(),
            Token::OpNeq => "!=".to_string(),
            Token::OpLt => "<".to_string(),
            Token::OpGt => ">".to_string(),
            Token::OpLe => "<=".to_string(),
            Token::OpGe => ">=".to_string(),
            Token::OpAdd => "+".to_string(),
            Token::OpSub => "-".to_string(),
            Token::OpMul => "*".to_string(),
            Token::OpDiv => "/".to_string(),
            Token::OpAnd => "&".to_string(),
            Token::OpOr => "|".to_string(),
            Token::OpAndAnd => "&&".to_string(),
            Token::OpOrOr => "||".to_string(),
            Token::OpXor => "^".to_string(),
            Token::OpNot => "!".to_string(),
            Token::Percent => "%".to_string(),
            Token::OpIncrement => "++".to_string(),
            Token::OpDecrement => "--".to_string(),
            Token::OpAddAssign => "+=".to_string(),
            Token::OpSubAssign => "-=".to_string(),
            Token::OpMulAssign => "*=".to_string(),
            Token::OpDivAssign => "/=".to_string(),
            Token::ParenOpen => "(".to_string(),
            Token::ParenClose => ")".to_string(),
            Token::BraceOpen => "{".to_string(),
            Token::BraceClose => "}".to_string(),
            Token::BracketOpen => "[".to_string(),
            Token::BracketClose => "]".to_string(),
            Token::Comma => ",".to_string(),
            Token::Colon => ":".to_string(),
            Token::PathSep => "::".to_string(),
            Token::Semicolon => ";".to_string(),
            Token::Arrow => "->".to_string(),
            Token::Dot => ".".to_string(),
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line > 0 {
            write!(f, "{}:{}: {}", self.line, self.column, self.message)?;
        } else {
            write!(f, "{}", self.message)?;
        }
        write!(f, "\n  hint: {}", self.hint)
    }
}
