//! Parser tests: structure, precedence, error reporting and recovery.
use qclang_compiler::ast::*;
use qclang_compiler::lexer::lex;
use qclang_compiler::parser::{ParseError, Parser};

fn parse(src: &str) -> (Program, Vec<ParseError>) {
    let (tokens, lex_errors) = lex(src);
    assert!(lex_errors.is_empty(), "{:?}", lex_errors);
    let mut parser = Parser::new(tokens.into_iter(), src.to_string());
    let program = parser.parse_program();
    (program, parser.errors)
}

fn parse_ok(src: &str) -> Program {
    let (program, errors) = parse(src);
    assert!(errors.is_empty(), "unexpected parse errors: {:#?}", errors);
    program
}

/// Parse `expr` as the initializer of `let x: int = <expr>;`.
fn expr(src: &str) -> Expr {
    let program = parse_ok(&format!(
        "fn main() -> int {{ let x: int = {}; return 0; }}",
        src
    ));
    match &program.functions[0].body[0] {
        Stmt::Let(_, _, e, _, _) => e.clone(),
        other => panic!("unexpected statement {:?}", other),
    }
}

/// Render an expression as a fully parenthesised string (spans ignored).
fn show(e: &Expr) -> String {
    match e {
        Expr::LiteralInt(i, _) => i.to_string(),
        Expr::LiteralBool(b, _) => b.to_string(),
        Expr::Variable(n, _) => n.clone(),
        Expr::BinaryOp(l, op, r, _) => format!("({} {:?} {})", show(l), op, show(r)),
        Expr::UnaryOp(op, x, _) => format!("({:?} {})", op, show(x)),
        Expr::Index(b, i, _) => format!("{}[{}]", show(b), show(i)),
        Expr::MemberAccess(b, f, _) => format!("{}.{}", show(b), f),
        Expr::Call(n, args, _) => format!(
            "{}({})",
            n,
            args.iter().map(show).collect::<Vec<_>>().join(", ")
        ),
        Expr::Tuple(items, _) => format!(
            "({})",
            items.iter().map(show).collect::<Vec<_>>().join(", ")
        ),
        other => format!("{:?}", other),
    }
}

#[test]
fn multiplicative_binds_tighter_than_additive() {
    assert_eq!(show(&expr("1 + 2 * 3")), "(1 Add (2 Mul 3))");
    assert_eq!(show(&expr("1 * 2 + 3")), "((1 Mul 2) Add 3)");
}

#[test]
fn binary_operators_are_left_associative() {
    assert_eq!(show(&expr("10 - 4 - 3")), "((10 Sub 4) Sub 3)");
    assert_eq!(show(&expr("16 / 4 / 2")), "((16 Div 4) Div 2)");
}

#[test]
fn comparison_and_logical_precedence() {
    // | < & < == < relational < additive
    assert_eq!(
        show(&expr("a | b & c == d < e + f")),
        "(a Or (b And (c Eq (d Lt (e Add f)))))"
    );
}

#[test]
fn unary_and_parentheses() {
    assert_eq!(show(&expr("-(1 + 2) * 3")), "((Neg (1 Add 2)) Mul 3)");
    assert_eq!(show(&expr("!true")), "(Not true)");
}

#[test]
fn assignment_is_right_associative() {
    assert_eq!(show(&expr("a = b = 1")), "(a Assign (b Assign 1))");
}

#[test]
fn tuples_indexing_and_members() {
    assert_eq!(show(&expr("(1, 2, 3)")), "(1, 2, 3)");
    assert_eq!(show(&expr("q[i + 1]")), "q[(i Add 1)]");
    assert_eq!(show(&expr("p.0")), "p.0");
    assert_eq!(show(&expr("s.inner.x")), "s.inner.x");
}

#[test]
fn gate_and_measure_calls_are_recognised() {
    let program = parse_ok(
        "fn main() -> int { H(q); CNOT(a, b); RX(1.5, q); let r: cbit = measure(q); return 0; }",
    );
    let body = &program.functions[0].body;
    assert!(
        matches!(&body[0], Stmt::Expr(Expr::GateApply(g, args, _), _) if **g == Gate::H && args.len() == 1)
    );
    assert!(
        matches!(&body[1], Stmt::Expr(Expr::GateApply(g, args, _), _) if **g == Gate::CNOT && args.len() == 2)
    );
    // The angle is stored in the gate, the qubit in the argument list.
    assert!(
        matches!(&body[2], Stmt::Expr(Expr::GateApply(g, args, _), _) if matches!(**g, Gate::RX(_)) && args.len() == 1)
    );
    assert!(matches!(
        &body[3],
        Stmt::Let(_, Type::Cbit, Expr::Measure(..), _, _)
    ));
}

#[test]
fn declarations() {
    let program = parse_ok(
        "type Pair = (qubit, qubit);
         struct S { id: int, q: qubit, };
         fn main() -> int {
             qreg q[3] = |010>;
             mut cbit c[3];
             let mut n: int = 0;
             qubit a = |1>;
             return 0;
         }",
    );
    assert_eq!(program.type_aliases.len(), 1);
    assert_eq!(program.struct_defs[0].fields.len(), 2);
    let body = &program.functions[0].body;
    assert!(
        matches!(&body[0], Stmt::Let(n, Type::Qreg(3), Expr::LiteralQubit(..), false, _) if n == "q")
    );
    assert!(matches!(&body[1], Stmt::Let(n, Type::Array(_, 3), _, true, _) if n == "c"));
    assert!(matches!(&body[2], Stmt::Let(_, Type::Int, _, true, _)));
}

#[test]
fn control_flow() {
    let program = parse_ok(
        "fn main() -> int {
             for i in range(0, 10, 2) { if (i == 4) { break; } else { continue; } }
             qfor j in range(0, 2) { }
             while (false) { }
             return 0;
         }",
    );
    let body = &program.functions[0].body;
    assert!(matches!(&body[0], Stmt::ForRange(v, _, _, Some(_), _, _) if v == "i"));
    assert!(matches!(&body[1], Stmt::QForRange(..)));
    assert!(matches!(&body[2], Stmt::While(..)));
}

#[test]
fn unparenthesised_if_condition_is_not_a_struct_literal() {
    // Regression: `x {` used to be parsed as the struct literal `x { ... }`.
    let program = parse_ok("fn main() -> int { let x: bool = true; if x { return 1; } return 0; }");
    assert!(matches!(
        &program.functions[0].body[1],
        Stmt::If(Expr::Variable(..), _, None, _)
    ));
}

#[test]
fn struct_literal_allowed_inside_parentheses_in_condition() {
    // Inside parentheses or call arguments, `Name {` is a struct literal again.
    parse_ok("struct P { a: int, }; fn f(p: P) -> int { return p.a; } fn main() -> int { if (f(P { a: 1 }) == 1) { return 1; } return 0; }");
}

#[test]
fn tuple_destructuring_is_reported_not_dropped() {
    // Regression: the bindings used to be silently discarded.
    let (_, errors) = parse("fn main() -> int { let (a, b): (int, int) = (1, 2); return 0; }");
    assert!(errors
        .iter()
        .any(|e| e.message.contains("Tuple destructuring")));
}

#[test]
fn errors_carry_positions() {
    let (_, errors) = parse("fn main() -> int {\n  let x: int = ;\n  return 0;\n}");
    assert_eq!(errors.len(), 1);
    assert_eq!((errors[0].line, errors[0].column), (2, 16));
}

#[test]
fn unexpected_eof_points_at_last_token() {
    let (_, errors) = parse("fn main() -> int {\n  return 0;");
    let last = errors.last().unwrap();
    assert!(last.message.contains("end of file"), "{:?}", errors);
    assert_eq!(last.line, 2);
}

#[test]
fn recovery_does_not_skip_the_next_function() {
    // Regression: recovery used to consume the next `fn`, hiding its errors.
    let (program, errors) = parse(
        "fn broken( -> int { return 0; }
         fn second() -> int { let y: int = ; return 0; }
         fn main() -> int { return 0; }",
    );
    assert!(errors.iter().any(|e| e.line == 1));
    assert!(
        errors.iter().any(|e| e.line == 2),
        "second function was skipped: {:?}",
        errors
    );
    assert!(program.functions.iter().any(|f| f.name == "main"));
}

#[test]
fn statement_at_top_level_is_reported() {
    // Regression: top-level junk used to be skipped silently.
    let (program, errors) = parse(
        "let x: int = 1;
fn main() -> int { return 0; }",
    );
    assert_eq!(errors.len(), 1, "{:?}", errors);
    assert!(errors[0].message.contains("at top level"));
    assert_eq!(program.functions.len(), 1);
}
