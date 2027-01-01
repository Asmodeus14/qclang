// lexer.rs - COMPLETE FOR PHASE 1.3
use crate::ast::{BitString, Span};
use logos::Logos;

#[derive(Logos, Debug, PartialEq, Clone)]
// Comments and white space
#[logos(skip r"//[^\n]*")]
#[logos(skip r"/\*[^*]*\*+(?:[^/*][^*]*\*+)*/")]
#[logos(skip r"[ \t\n\r\f]+")]
pub enum Token {
    // Keywords
    #[token("int")]
    KwInt,
    #[token("float")]
    KwFloat,
    #[token("bool")]
    KwBool,
    #[token("string")]
    KwString,
    #[token("qubit")]
    KwQubit,
    #[token("qreg")]
    KwQreg,
    #[token("cbit")]
    KwCbit,

    // Control flow keywords
    #[token("if")]
    KwIf,
    #[token("else")]
    KwElse,
    #[token("while")]
    KwWhile,
    #[token("for")]
    KwFor,
    #[token("break")]
    KwBreak,
    #[token("continue")]
    KwContinue,
    #[token("return")]
    KwReturn,

    // Function and variable keywords
    #[token("fn")]
    KwFn,
    #[token("let")]
    KwLet,
    #[token("mut")]
    KwMut,
    #[token("in")]
    KwIn,

    // Quantum control flow keywords
    #[token("qif")]
    KwQIf,
    #[token("qelse")]
    KwQElse,
    #[token("qfor")]
    KwQFor,

    // Range keyword
    #[token("range")]
    KwRange,

    // Type system keywords
    #[token("type")]
    KwType,
    #[token("struct")]
    KwStruct,
    #[token("tuple")]
    KwTuple,

    // Boolean literals
    #[token("true")]
    KwTrue,
    #[token("false")]
    KwFalse,

    // Literals
    #[regex(r"[0-9]+", |lex| lex.slice().parse().ok())]
    IntLiteral(i64),
    #[regex(r"[0-9]+\.[0-9]*", |lex| lex.slice().parse().ok())]
    FloatLiteral(f64),
    #[regex(r#""[^"]*""#, |lex| lex.slice()[1..lex.slice().len()-1].to_string())]
    StringLiteral(String),

    #[regex(r"\|[01]+>", |lex| {
        let s = lex.slice();
        let state_str = &s[1..s.len()-1];
        let bits: Vec<u8> = state_str.chars()
            .map(|c| if c == '0' { 0u8 } else { 1u8 })
            .collect();
        Some(BitString::new(bits, Span::default()))
    })]
    QubitLiteral(BitString),

    /// Digits 0 and 1 that are too long for an integer: `10000000000000000000`. Promises use them
    /// for 20 qubits. Everywhere else they are an integer that is out of range.
    LongBits(BitString),

    // Identifiers
    #[regex(r"[a-zA-Z_][a-zA-Z0-9_]*", |lex| lex.slice().to_string())]
    Ident(String),

    // Operators
    #[token("=")]
    OpAssign,
    #[token("==")]
    OpEq,
    #[token("!=")]
    OpNeq,
    #[token("<")]
    OpLt,
    #[token(">")]
    OpGt,
    #[token("<=")]
    OpLe,
    #[token(">=")]
    OpGe,
    #[token("+")]
    OpAdd,
    #[token("-")]
    OpSub,
    #[token("*")]
    OpMul,
    #[token("/")]
    OpDiv,
    #[token("&")]
    OpAnd,
    #[token("|")]
    OpOr,
    #[token("&&")]
    OpAndAnd,
    #[token("||")]
    OpOrOr,
    #[token("^")]
    OpXor,
    #[token("!")]
    OpNot,
    /// Only used by promises: `expect 0: 50%`.
    #[token("%")]
    Percent,
    #[token("++")]
    OpIncrement,
    #[token("--")]
    OpDecrement,
    #[token("+=")]
    OpAddAssign,
    #[token("-=")]
    OpSubAssign,
    #[token("*=")]
    OpMulAssign,
    #[token("/=")]
    OpDivAssign,

    // Delimiters
    #[token("(")]
    ParenOpen,
    #[token(")")]
    ParenClose,
    #[token("{")]
    BraceOpen,
    #[token("}")]
    BraceClose,
    #[token("[")]
    BracketOpen,
    #[token("]")]
    BracketClose,
    #[token(",")]
    Comma,
    #[token(":")]
    Colon,
    /// Between a module and its function: `states::ghz3`.
    #[token("::")]
    PathSep,
    #[token(";")]
    Semicolon,
    #[token("->")]
    Arrow,
    #[token(".")]
    Dot,
}

/// A lexical error: an input slice that matches no token.
#[derive(Debug, Clone, PartialEq)]
pub struct LexError {
    pub line: usize,
    pub column: usize,
    pub message: String,
    pub hint: &'static str,
}

impl std::fmt::Display for LexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}

/// Tokenize `source`, returning tokens with 1-based (line, column) positions
/// and every lexical error encountered. Lexing continues after an error so
/// that all problems are reported at once.
pub fn lex(source: &str) -> (Vec<(Token, usize, usize)>, Vec<LexError>) {
    let mut tokens = Vec::new();
    let mut errors = Vec::new();
    let mut lexer = Token::lexer(source);

    // Incremental line tracking: (byte offset scanned so far, line, offset of line start)
    let mut scanned = 0;
    let mut line = 1;
    let mut line_start = 0;

    while let Some(result) = lexer.next() {
        let span = lexer.span();
        for (i, b) in source.as_bytes()[scanned..span.start].iter().enumerate() {
            if *b == b'\n' {
                line += 1;
                line_start = scanned + i + 1;
            }
        }
        scanned = span.start;
        let column = source[line_start..span.start].chars().count() + 1;

        match result {
            Ok(token) => tokens.push((token, line, column)),
            Err(_) if lexer.slice().bytes().all(|b| matches!(b, b'0' | b'1')) => {
                let bits = lexer.slice().bytes().map(|b| b - b'0').collect();
                let bits = BitString::new(bits, Span::default());
                tokens.push((Token::LongBits(bits), line, column));
            }
            Err(_) => {
                let slice = lexer.slice();
                let (message, hint) = if slice.chars().all(|c| c.is_ascii_digit()) {
                    out_of_range(slice)
                } else if slice.starts_with('"') {
                    let message = "unterminated string literal".to_string();
                    (message, "Close it with `\"` on the same line")
                } else if slice.starts_with("/*") {
                    let message = "unterminated block comment".to_string();
                    (message, "Close it with `*/`")
                } else {
                    let message = format!("unexpected character '{}'", slice);
                    (
                        message,
                        "Remove it. Names use the letters a to z, digits and `_`",
                    )
                };
                errors.push(LexError {
                    line,
                    column,
                    message,
                    hint,
                });
            }
        }
    }

    (tokens, errors)
}

/// The message and the hint for an integer that does not fit into 64 bits.
pub(crate) fn out_of_range(digits: &str) -> (String, &'static str) {
    let message = format!("integer literal '{digits}' is out of range for a 64-bit integer");
    (message, "Write it as a float, with a decimal point")
}

/// Tokenize `source`, discarding lexical errors.
///
/// Prefer [`lex`], which also reports errors; this wrapper is kept for API
/// compatibility.
pub fn tokenize(source: &str) -> Vec<(Token, usize, usize)> {
    lex(source).0
}

/// True if `word` is a reserved word of the language rather than an identifier.
///
/// Asked of the **lexer itself** rather than answered from a second list. `logos` already decides
/// this for every token it produces: a word it classifies as anything other than [`Token::Ident`] is
/// by definition reserved. So a keyword added to the token enum is highlighted from the moment it
/// exists, and a list that drifts out of step with the grammar cannot happen — which is the usual
/// failure of hand-maintained editor keyword tables.
pub fn is_keyword(word: &str) -> bool {
    if word.is_empty() || !word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    let mut lex = Token::lexer(word);
    let first = lex.next();
    // One token, and not an identifier or a literal.
    lex.next().is_none()
        && matches!(first, Some(Ok(ref t)) if !matches!(
            t,
            Token::Ident(_) | Token::IntLiteral(_) | Token::FloatLiteral(_) | Token::StringLiteral(_)
        ))
}

/// Is this the name of a built-in gate, in upper or lower case?
pub fn is_gate_name(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        "h" | "x"
            | "y"
            | "z"
            | "s"
            | "sdg"
            | "t"
            | "tdg"
            | "sx"
            | "p"
            | "rx"
            | "ry"
            | "rz"
            | "u"
            | "cnot"
            | "cy"
            | "cz"
            | "ch"
            | "cp"
            | "crx"
            | "cry"
            | "crz"
            | "swap"
            | "ccx"
            | "cswap"
    )
}

/// Gates that version 0.3.0 did not have. Programs from that time define functions such as `ccx`
/// themselves, and these programs have to keep their meaning. So a function with the name of one of
/// these gates replaces the gate in its program. The names of the older gates are reserved.
pub fn is_replaceable_gate(name: &str) -> bool {
    is_gate_name(name)
        && !matches!(
            name.to_lowercase().as_str(),
            "h" | "x" | "y" | "z" | "s" | "t" | "rx" | "ry" | "rz" | "cnot" | "swap"
        )
}
