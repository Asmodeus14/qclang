//! Lexer tests: tokens, positions and error reporting.
use qclang_compiler::lexer::{lex, Token};

fn kinds(src: &str) -> Vec<Token> {
    let (tokens, errors) = lex(src);
    assert!(errors.is_empty(), "unexpected lex errors: {:?}", errors);
    tokens.into_iter().map(|(t, _, _)| t).collect()
}

#[test]
fn keywords_and_identifiers() {
    assert_eq!(
        kinds("fn let mut qreg qubit cbit qif qfor foo _bar x1"),
        vec![
            Token::KwFn,
            Token::KwLet,
            Token::KwMut,
            Token::KwQreg,
            Token::KwQubit,
            Token::KwCbit,
            Token::KwQIf,
            Token::KwQFor,
            Token::Ident("foo".into()),
            Token::Ident("_bar".into()),
            Token::Ident("x1".into()),
        ]
    );
}

#[test]
fn boolean_literals_are_keywords() {
    assert_eq!(kinds("true false"), vec![Token::KwTrue, Token::KwFalse]);
    // ... but only as whole words
    assert_eq!(kinds("trueish"), vec![Token::Ident("trueish".into())]);
}

#[test]
fn numeric_and_string_literals() {
    assert_eq!(
        kinds(r#"42 3.25 1. "hi there""#),
        vec![
            Token::IntLiteral(42),
            Token::FloatLiteral(3.25),
            Token::FloatLiteral(1.0),
            Token::StringLiteral("hi there".into()),
        ]
    );
}

#[test]
fn ket_literal() {
    match &kinds("|0110>")[..] {
        [Token::QubitLiteral(bits)] => assert_eq!(bits.bits, vec![0, 1, 1, 0]),
        other => panic!("unexpected tokens {:?}", other),
    }
}

#[test]
fn multi_character_operators_use_longest_match() {
    assert_eq!(
        kinds("== != <= >= && || -> += -= *= /= ++ --"),
        vec![
            Token::OpEq,
            Token::OpNeq,
            Token::OpLe,
            Token::OpGe,
            Token::OpAndAnd,
            Token::OpOrOr,
            Token::Arrow,
            Token::OpAddAssign,
            Token::OpSubAssign,
            Token::OpMulAssign,
            Token::OpDivAssign,
            Token::OpIncrement,
            Token::OpDecrement,
        ]
    );
    assert_eq!(
        kinds("&&& ||| & & | |"),
        vec![
            Token::OpAndAnd,
            Token::OpAnd,
            Token::OpOrOr,
            Token::OpOr,
            Token::OpAnd,
            Token::OpAnd,
            Token::OpOr,
            Token::OpOr,
        ]
    );
    // Not the state `|0>`.
    assert_eq!(
        kinds("a||0>b")[1..4],
        [Token::OpOrOr, Token::IntLiteral(0), Token::OpGt]
    );
}

#[test]
fn comments_are_skipped() {
    assert_eq!(
        kinds("a // line comment\n/* block\n comment */ b"),
        vec![Token::Ident("a".into()), Token::Ident("b".into())]
    );
}

#[test]
fn positions_are_one_based_line_and_column() {
    let (tokens, _) = lex("fn main\n  let\n\nx");
    let pos: Vec<(usize, usize)> = tokens.iter().map(|(_, l, c)| (*l, *c)).collect();
    assert_eq!(pos, vec![(1, 1), (1, 4), (2, 3), (4, 1)]);
}

#[test]
fn token_at_start_of_line_has_correct_line() {
    // Regression: the old implementation used `lines()` on the prefix, which
    // drops a trailing empty line and reported line N-1 here.
    let (tokens, _) = lex("a\nb");
    assert_eq!((tokens[1].1, tokens[1].2), (2, 1));
}

#[test]
fn columns_count_characters_not_bytes() {
    let (tokens, _) = lex("// é\n\"é\" x");
    assert_eq!(tokens[1].0, Token::Ident("x".into()));
    assert_eq!((tokens[1].1, tokens[1].2), (2, 5));
}

#[test]
fn crlf_line_endings() {
    let (tokens, _) = lex("a\r\nb\r\n  c");
    let pos: Vec<(usize, usize)> = tokens.iter().map(|(_, l, c)| (*l, *c)).collect();
    assert_eq!(pos, vec![(1, 1), (2, 1), (3, 3)]);
}

#[test]
fn unexpected_character_is_reported_not_dropped() {
    let (tokens, errors) = lex("H(q) @;");
    assert_eq!(errors.len(), 1);
    assert_eq!((errors[0].line, errors[0].column), (1, 6));
    assert!(errors[0].message.contains("unexpected character '@'"));
    // lexing continues after the error
    assert_eq!(tokens.last().unwrap().0, Token::Semicolon);
}

#[test]
fn integer_overflow_is_an_error() {
    let (_, errors) = lex("99999999999999999999");
    assert_eq!(errors.len(), 1);
    assert!(errors[0].message.contains("out of range"));
}

#[test]
fn digits_of_twenty_qubits_are_not_an_overflow() {
    for (source, first) in [("10000000000000000000", 1), ("011111111111111111111", 0)] {
        let (tokens, errors) = lex(source);
        assert!(errors.is_empty(), "{errors:?}");
        match &tokens[..] {
            [(Token::LongBits(digits), 1, 1)] => {
                assert_eq!((digits.bits.len(), digits.bits[0]), (source.len(), first));
            }
            other => panic!("{other:?}"),
        }
    }
    // What fits is an integer, as it always was.
    for (source, number) in [
        ("1111111111111111111", 1_111_111_111_111_111_111),
        ("00000000000000000001", 1),
        ("9223372036854775807", i64::MAX),
    ] {
        assert_eq!(lex(source).0, [(Token::IntLiteral(number), 1, 1)]);
    }
    for source in ["9223372036854775808", "10000000000000000002"] {
        let (tokens, errors) = lex(source);
        assert!(tokens.is_empty(), "{tokens:?}");
        assert!(errors[0].message.contains("out of range"));
    }
}

#[test]
fn unterminated_string_is_an_error() {
    let (_, errors) = lex("let s: string = \"abc");
    assert!(!errors.is_empty());
    assert!(
        errors[0].message.contains("unterminated string")
            || errors[0].message.contains("unexpected character")
    );
}

#[test]
fn non_ascii_identifier_is_an_error() {
    let (_, errors) = lex("let é = 1;");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].column, 5);
}

#[test]
fn compile_fails_on_lexical_error() {
    let errors = qclang_compiler::Compiler::compile_with_stats(
        "fn main() -> int { qubit q = |0>; H(q) $; return 0; }",
        false,
    )
    .unwrap_err();
    assert!(
        errors[0].starts_with("Lexical error at line 1:"),
        "{:?}",
        errors
    );
}
