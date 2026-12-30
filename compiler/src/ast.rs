// ast.rs - COMPLETE FOR PHASE 1.3
#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Int,
    Float,
    Bool,
    String,
    Qubit,
    Qreg(usize),
    Cbit,
    Array(Box<Type>, usize),
    Function(Vec<Type>, Box<Type>),
    Unit,
    Tuple(Vec<Type>),
    Named(String),
}

impl std::fmt::Display for Type {
    /// As written in a program, e.g. `qreg[2]`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let list = |types: &[Type]| {
            let types = types.iter().map(Type::to_string);
            types.collect::<Vec<_>>().join(", ")
        };
        match self {
            Type::Int => f.write_str("int"),
            Type::Float => f.write_str("float"),
            Type::Bool => f.write_str("bool"),
            Type::String => f.write_str("string"),
            Type::Qubit => f.write_str("qubit"),
            Type::Cbit => f.write_str("cbit"),
            Type::Unit => f.write_str("()"),
            Type::Qreg(size) => write!(f, "qreg[{}]", size),
            Type::Array(inner, size) => write!(f, "{}[{}]", inner, size),
            Type::Function(params, result) => write!(f, "fn({}) -> {}", list(params), result),
            Type::Tuple(types) => write!(f, "({})", list(types)),
            Type::Named(name) => f.write_str(name),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Gate {
    H,
    X,
    Y,
    Z,
    S,
    Sdg,
    T,
    Tdg,
    SX,
    P(Box<Expr>),
    RX(Box<Expr>),
    RY(Box<Expr>),
    RZ(Box<Expr>),
    /// Any gate on one qubit: `U(theta, phi, lambda, q)` is `P(lambda, q); RY(theta, q); P(phi, q);`.
    U(Box<Expr>, Box<Expr>, Box<Expr>),
    // The control comes first.
    CNOT,
    CY,
    CZ,
    CH,
    CP(Box<Expr>),
    CRX(Box<Expr>),
    CRY(Box<Expr>),
    CRZ(Box<Expr>),
    SWAP,
    /// Two controls, then the target.
    CCX,
    /// One control, then the two qubits to swap.
    CSWAP,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BitString {
    pub bits: Vec<u8>,
    pub span: Span,
}

impl BitString {
    pub fn new(bits: Vec<u8>, span: Span) -> Self {
        BitString { bits, span }
    }
}

impl std::fmt::Display for BitString {
    /// Ket notation, e.g. `|010>`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("|")?;
        for bit in &self.bits {
            f.write_str(if *bit == 0 { "0" } else { "1" })?;
        }
        f.write_str(">")
    }
}

#[derive(Clone, PartialEq)]
pub struct Span {
    pub line: usize,
    pub column: usize,
    pub start: usize,
    pub end: usize,
    /// The number of the file in [`Sources`](crate::diagnostic::Sources). The program itself is 0.
    pub file: usize,
}

impl std::fmt::Debug for Span {
    /// The file is only shown if it is another one than the program itself.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = f.debug_struct("Span");
        out.field("line", &self.line)
            .field("column", &self.column)
            .field("start", &self.start)
            .field("end", &self.end);
        if self.file != 0 {
            out.field("file", &self.file);
        }
        out.finish()
    }
}

impl Span {
    pub fn new(line: usize, column: usize, start: usize, end: usize) -> Self {
        Self {
            line,
            column,
            start,
            end,
            file: 0,
        }
    }

    pub fn merge(&self, other: &Span) -> Span {
        Span {
            line: self.line,
            column: self.column,
            start: self.start.min(other.start),
            end: self.end.max(other.end),
            file: self.file,
        }
    }
}

impl Default for Span {
    fn default() -> Self {
        Span::new(1, 1, 0, 0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructField {
    pub name: String,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructDef {
    pub name: String,
    pub fields: Vec<StructField>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeAlias {
    pub name: String,
    pub target: Type,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    LiteralInt(i64, Span),
    LiteralFloat(f64, Span),
    LiteralBool(bool, Span),
    LiteralString(String, Span),
    LiteralQubit(BitString, Span),

    Variable(String, Span),
    BinaryOp(Box<Expr>, BinaryOp, Box<Expr>, Span),
    UnaryOp(UnaryOp, Box<Expr>, Span),
    /// The name can have a module in front, as in `states::ghz3`. Then `start` of the span is the
    /// first token of the name.
    Call(String, Vec<Expr>, Span),
    Index(Box<Expr>, Box<Expr>, Span),
    MemberAccess(Box<Expr>, String, Span),

    Measure(Box<Expr>, Span),
    GateApply(Box<Gate>, Vec<Expr>, Span),

    Tuple(Vec<Expr>, Span),
    StructLiteral(String, Vec<(String, Expr)>, Span),
}

// ADD Hash and Eq derives to BinaryOp
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    Neq,
    Lt,
    Gt,
    Le,
    Ge,
    /// `&`: both sides are always evaluated.
    And,
    /// `|`: both sides are always evaluated.
    Or,
    /// `&&`: the right side is only evaluated if the left side can be true.
    AndAnd,
    /// `||`: the right side is only evaluated if the left side can be false.
    OrOr,
    Xor,
    Assign,
    AddAssign,
    SubAssign,
    MulAssign,
    DivAssign,
}

impl std::fmt::Display for BinaryOp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Eq => "==",
            BinaryOp::Neq => "!=",
            BinaryOp::Lt => "<",
            BinaryOp::Gt => ">",
            BinaryOp::Le => "<=",
            BinaryOp::Ge => ">=",
            BinaryOp::And => "&",
            BinaryOp::Or => "|",
            BinaryOp::AndAnd => "&&",
            BinaryOp::OrOr => "||",
            BinaryOp::Xor => "^",
            BinaryOp::Assign => "=",
            BinaryOp::AddAssign => "+=",
            BinaryOp::SubAssign => "-=",
            BinaryOp::MulAssign => "*=",
            BinaryOp::DivAssign => "/=",
        })
    }
}

impl BinaryOp {
    /// What a compound assignment does before it stores the result: `+` for `+=`.
    pub fn compound(&self) -> Option<BinaryOp> {
        match self {
            BinaryOp::AddAssign => Some(BinaryOp::Add),
            BinaryOp::SubAssign => Some(BinaryOp::Sub),
            BinaryOp::MulAssign => Some(BinaryOp::Mul),
            BinaryOp::DivAssign => Some(BinaryOp::Div),
            BinaryOp::Assign
            | BinaryOp::Add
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
            | BinaryOp::AndAnd
            | BinaryOp::OrOr
            | BinaryOp::Xor => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum UnaryOp {
    Neg,
    Not,
    PreIncrement,
    PostIncrement,
    PreDecrement,
    PostDecrement,
    Increment,
    Decrement,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Expr(Expr, Span),
    Let(String, Type, Expr, bool, Span),
    Assign(String, Expr, Span),
    Block(Vec<Stmt>, Span),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>, Span),
    While(Expr, Box<Stmt>, Span),
    ForRange(
        String,
        Box<Expr>,
        Box<Expr>,
        Option<Box<Expr>>,
        Box<Stmt>,
        Span,
    ),
    Return(Option<Expr>, Span),

    Break(Span),
    Continue(Span),

    QIf(Box<Expr>, Box<Stmt>, Option<Box<Stmt>>, Span),
    QForRange(
        String,
        Box<Expr>,
        Box<Expr>,
        Option<Box<Expr>>,
        Box<Stmt>,
        Span,
    ),

    TypeAlias(TypeAlias, Span),
    StructDef(StructDef, Span),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub ty: Type,
    pub mutable: bool,
    /// The caller keeps the argument: `fn plus(inout q: qubit)`.
    pub inout: bool,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub name: String,
    /// `pub fn`: other files may call it.
    pub public: bool,
    pub params: Vec<Param>,
    pub return_type: Type,
    /// `given ... expect ...`, between the header and the body.
    pub promises: Vec<Promise>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

/// What a function promises to do. Checked by [`crate::promise`] on every build.
#[derive(Debug, Clone, PartialEq)]
pub struct Promise {
    /// `None` if the promise does not say which input it is about.
    pub given: Option<Given>,
    /// Values of classical parameters: `given 0, angle = 0.5`.
    pub values: Vec<(String, Expr, Span)>,
    pub expect: Expect,
    /// `expect exactly`: the global phase has to be right too.
    pub exactly: bool,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Given {
    /// Every input, including superpositions and entangled ones.
    Any,
    /// One digit for each qubit and classical bit of the parameters.
    Digits(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expect {
    /// `00: 50%, 11: 50%`
    Percent(Vec<Percentage>),
    /// `|00> + |11>`
    State(Vec<Term>),
    /// `same as other_fn`
    SameAs(String, Span),
    /// `same as input`
    SameAsInput,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Percentage {
    pub digits: Vec<u8>,
    pub percent: Decimal,
    pub span: Span,
}

/// An amplitude and its basis state: `(0.5 + 0.5i)|01>`.
#[derive(Debug, Clone, PartialEq)]
pub struct Term {
    pub digits: Vec<u8>,
    pub re: Decimal,
    pub im: Decimal,
    pub span: Span,
}

/// A number as written in the source.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Decimal {
    pub value: f64,
    /// Digits after the decimal point.
    pub places: usize,
}

impl Decimal {
    /// How far the real value can be from the written one: half of the last
    /// decimal place. Whole numbers are exact.
    pub fn rounding(&self) -> f64 {
        if self.places == 0 {
            0.0
        } else {
            0.5 * 10f64.powi(-(self.places as i32))
        }
    }
}

/// `import std::states;` or `import "lib/adders.qc" as wide;`
#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    pub module: ModulePath,
    /// The name after `as`.
    pub alias: Option<String>,
    /// Below the first function, struct or type, where it is an error.
    pub late: bool,
    /// The path only, without `import`.
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ModulePath {
    /// `std::states`
    Std(String),
    /// `"lib/adders.qc"`, as written.
    File(String),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Program {
    pub imports: Vec<Import>,
    pub functions: Vec<Function>,
    pub type_aliases: Vec<TypeAlias>,
    pub struct_defs: Vec<StructDef>,
    pub source: Option<String>,
}

impl Expr {
    pub fn span(&self) -> &Span {
        match self {
            Expr::LiteralInt(_, span)
            | Expr::LiteralFloat(_, span)
            | Expr::LiteralBool(_, span)
            | Expr::LiteralString(_, span)
            | Expr::LiteralQubit(_, span)
            | Expr::Variable(_, span)
            | Expr::BinaryOp(_, _, _, span)
            | Expr::UnaryOp(_, _, span)
            | Expr::Call(_, _, span)
            | Expr::Index(_, _, span)
            | Expr::MemberAccess(_, _, span)
            | Expr::Measure(_, span)
            | Expr::GateApply(_, _, span)
            | Expr::Tuple(_, span)
            | Expr::StructLiteral(_, _, span) => span,
        }
    }

    /// Whether this is a variable, or an element or field of one.
    pub fn is_place(&self) -> bool {
        match self {
            Expr::Variable(..) => true,
            Expr::Index(base, _, _) | Expr::MemberAccess(base, _, _) => base.is_place(),
            _ => false,
        }
    }
}

impl Function {
    /// Whether the caller gets any argument back.
    pub fn has_inout(&self) -> bool {
        self.params.iter().any(|p| p.inout)
    }
}

impl Stmt {
    pub fn span(&self) -> &Span {
        match self {
            Stmt::Expr(_, span)
            | Stmt::Let(_, _, _, _, span)
            | Stmt::Assign(_, _, span)
            | Stmt::Block(_, span)
            | Stmt::If(_, _, _, span)
            | Stmt::While(_, _, span)
            | Stmt::ForRange(_, _, _, _, _, span)
            | Stmt::Return(_, span)
            | Stmt::Break(span)
            | Stmt::Continue(span)
            | Stmt::QIf(_, _, _, span)
            | Stmt::QForRange(_, _, _, _, _, span)
            | Stmt::TypeAlias(_, span)
            | Stmt::StructDef(_, span) => span,
        }
    }
}

impl Gate {
    /// How many qubits it takes.
    pub fn arity(&self) -> usize {
        match self {
            Gate::H
            | Gate::X
            | Gate::Y
            | Gate::Z
            | Gate::S
            | Gate::Sdg
            | Gate::T
            | Gate::Tdg
            | Gate::SX
            | Gate::P(_)
            | Gate::RX(_)
            | Gate::RY(_)
            | Gate::RZ(_)
            | Gate::U(..) => 1,
            Gate::CNOT
            | Gate::CY
            | Gate::CZ
            | Gate::CH
            | Gate::CP(_)
            | Gate::CRX(_)
            | Gate::CRY(_)
            | Gate::CRZ(_)
            | Gate::SWAP => 2,
            Gate::CCX | Gate::CSWAP => 3,
        }
    }

    /// Like [`Gate::angles`], to change them.
    pub fn angles_mut(&mut self) -> Vec<&mut Expr> {
        match self {
            Gate::U(theta, phi, lambda) => vec![theta, phi, lambda],
            Gate::P(angle)
            | Gate::RX(angle)
            | Gate::RY(angle)
            | Gate::RZ(angle)
            | Gate::CP(angle)
            | Gate::CRX(angle)
            | Gate::CRY(angle)
            | Gate::CRZ(angle) => vec![angle],
            Gate::H
            | Gate::X
            | Gate::Y
            | Gate::Z
            | Gate::S
            | Gate::Sdg
            | Gate::T
            | Gate::Tdg
            | Gate::SX
            | Gate::CNOT
            | Gate::CY
            | Gate::CZ
            | Gate::CH
            | Gate::SWAP
            | Gate::CCX
            | Gate::CSWAP => Vec::new(),
        }
    }

    /// The angles, which come before the qubits.
    pub fn angles(&self) -> Vec<&Expr> {
        match self {
            Gate::U(theta, phi, lambda) => vec![theta, phi, lambda],
            Gate::P(angle)
            | Gate::RX(angle)
            | Gate::RY(angle)
            | Gate::RZ(angle)
            | Gate::CP(angle)
            | Gate::CRX(angle)
            | Gate::CRY(angle)
            | Gate::CRZ(angle) => vec![angle],
            Gate::H
            | Gate::X
            | Gate::Y
            | Gate::Z
            | Gate::S
            | Gate::Sdg
            | Gate::T
            | Gate::Tdg
            | Gate::SX
            | Gate::CNOT
            | Gate::CY
            | Gate::CZ
            | Gate::CH
            | Gate::SWAP
            | Gate::CCX
            | Gate::CSWAP => Vec::new(),
        }
    }
}
