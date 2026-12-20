use rson_rs::de;
use rson_rs::de::error::{Position, RsonDeError, RsonDeErrorKind, Span};
use serde_derive::Deserialize;

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct Point {
    x: i32,
    y: i32,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
enum Color {
    Red,
    Rgb(u8, u8, u8),
}

fn error<T: serde::de::DeserializeOwned + std::fmt::Debug>(input: &str) -> RsonDeError {
    de::from_str::<T>(input).unwrap_err()
}

fn message<T: serde::de::DeserializeOwned + std::fmt::Debug>(input: &str) -> String {
    let message = error::<T>(input).to_string();
    assert!(!message.contains("Expr::"), "{message}");
    message
}

#[test]
fn syntax_error() {
    let err = error::<Vec<u8>>("[1,\n 2 3]");
    assert!(matches!(err.kind, RsonDeErrorKind::Syntax(_)), "{err:?}");
    assert_eq!(err.position(), Some(Position { line: 2, column: 4 }));
    assert_eq!(
        err.span,
        Some(Span {
            start: Position { line: 2, column: 4 },
            end: Position { line: 2, column: 5 },
        })
    );
    assert!(err.to_string().starts_with("2:4: "), "{err}");
}

#[test]
fn empty_input() {
    assert_eq!(error::<u8>(""), RsonDeErrorKind::NoStatements.into());
    assert_eq!(error::<u8>("let a = 1;"), RsonDeErrorKind::ReturnExprNotFound.into());
}

#[test]
fn type_mismatch() {
    assert_eq!(message::<Vec<u8>>("[1,\n  \"a\"]"), "2:3: Expected u8, found `\"a\"`");
    assert_eq!(message::<bool>("1"), "1:1: Expected bool, found `1`");
    assert_eq!(message::<String>(" 'c'"), "1:2: Expected string, found `'c'`");
    assert_eq!(message::<Vec<u8>>("(1, 2)"), "1:1: Expected array, found `(1, 2)`");
    assert_eq!(
        message::<(u8, u8)>("(1, 2, 3)"),
        "1:1: Expected tuple of 2 elements, found `(1, 2, 3)`"
    );
    assert_eq!(
        message::<Point>("Other { x: 1, y: 2 }"),
        "1:1: Expected struct `Point`, found `Other { x: 1, y: 2 }`"
    );
    assert_eq!(
        message::<Color>("Other::Red"),
        "1:1: Expected enum `Color`, found `Other::Red`"
    );
    assert_eq!(message::<()>("1"), "1:1: Expected `()`, found `1`");
}

#[test]
fn long_expression_is_truncated() {
    assert_eq!(
        message::<u8>("[\n    1000000000,\n    2000000000,\n    3000000000,\n    4000000000,\n]"),
        "1:1: Expected u8, found `[ 1000000000, 2000000000, 3000000000, 40...`"
    );
}

#[test]
fn number_out_of_range() {
    assert_eq!(
        message::<u8>("300"),
        "1:1: Invalid u8 value: number too large to fit in target type"
    );
    assert_eq!(
        message::<Vec<i8>>("[0, -129]"),
        "1:5: Invalid i8 value: number too small to fit in target type"
    );
}

#[test]
fn unknown_variable() {
    let err = error::<Vec<u8>>("[1, x]");
    assert!(
        matches!(&err.kind, RsonDeErrorKind::UnknownVar(name) if name == "x"),
        "{err:?}"
    );
    assert_eq!(err.to_string(), "1:5: Unknown variable `x`");

    assert_eq!(message::<Point>("Point { x: 1, y }"), "1:15: Unknown variable `y`");
    assert_eq!(message::<u8>("x.a"), "1:1: Unknown variable `x`");
    assert_eq!(message::<u8>("let a = b;\na.c.d"), "1:9: Unknown variable `b`");

    let err = de::builder()
        .from_str("1")
        .unwrap()
        .deserialize_var::<u8>("x")
        .unwrap_err();
    assert_eq!(err, RsonDeErrorKind::VarNotFound("x".to_string()).into());
}

#[test]
fn duplicate_variable() {
    let err = error::<u8>("let a = 1;\nlet b = a;\nlet a = 2;\nb");
    assert!(
        matches!(&err.kind, RsonDeErrorKind::DuplicateVar(name) if name == "a"),
        "{err:?}"
    );
    assert_eq!(err.to_string(), "3:5: Variable `a` is already defined");

    assert_eq!(de::from_str::<u8>("let b = a;\nlet a = 1;\nb").unwrap(), 1);
}

#[test]
fn unknown_field() {
    assert_eq!(
        message::<i32>("let p = Point { x: 1, y: 2 };\np.z"),
        "2:3: No field `z` in `Point { x: 1, y: 2 }`"
    );
    assert_eq!(message::<i32>("let t = (1, 2);\nt.2"), "2:3: No field `2` in `(1, 2)`");
    assert_eq!(message::<i32>("let t = 5;\nt.x"), "2:3: No field `x` in `5`");
}

#[test]
fn recursive_variable() {
    assert_eq!(
        message::<u8>("let a = b;\nlet b = a;\na"),
        "2:9: Variable `a` is defined recursively"
    );
    assert_eq!(
        error::<u8>("let a = Point { x: a.x, y: 1 };\na.x.y").kind,
        RsonDeErrorKind::ExceededRecursionLimit
    );
    assert_eq!(
        error::<Point>("let a = Point { x: 1, ..b };\nlet b = Point { x: 1, ..a };\na").kind,
        RsonDeErrorKind::ExceededRecursionLimit
    );
}

#[test]
fn unsupported_statement() {
    let err = error::<u8>("let a = 1;\nfn f() {}\na");
    assert!(matches!(err.kind, RsonDeErrorKind::UnsupportedStmt(_)), "{err:?}");
    assert_eq!(err.to_string(), "2:1: Unsupported statement `fn f() {}`");

    assert_eq!(message::<u8>("mod a;\n1"), "1:1: Unsupported statement `mod a;`");
    assert_eq!(
        message::<u8>("const A: u8 = 1;\nA"),
        "1:1: Unsupported statement `const A: u8 = 1;`"
    );
    assert_eq!(message::<u8>("use a::*;\n1"), "1:1: Unsupported statement `use a::*;`");
    assert_eq!(
        message::<u8>("use ::a::B;\n1"),
        "1:1: Unsupported statement `use ::a::B;`"
    );
    assert_eq!(message::<u8>("1\n2"), "2:1: unexpected token, expected `;`");
    assert_eq!(
        message::<u8>("let (a, b) = (1, 2);\na"),
        "1:1: Unsupported statement `let (a, b) = (1, 2);`"
    );
    assert_eq!(message::<u8>("let a;\n1"), "1:1: Unsupported statement `let a;`");
    assert_eq!(message::<u8>("1;"), "1:1: Unsupported statement `1;`");
}

#[test]
fn serde_error_has_position() {
    assert_eq!(
        message::<Vec<Point>>("[\n    Point { x: 1, y: 2 },\n    Point { x: 1 },\n]"),
        "3:5: Missing field `y` in struct `Point`"
    );
    assert_eq!(
        message::<Point>("Point { x: 1, y: 2, y: 3 }"),
        "1:1: Duplicate field `y` in struct `Point`"
    );

    let err = error::<Vec<Color>>("[Red, Blue]");
    assert!(matches!(err.kind, RsonDeErrorKind::UnknownVariant { .. }), "{err:?}");
    assert_eq!(
        err.to_string(),
        "1:7: Unknown variant `Blue` in enum `Color`, expected `Red` or `Rgb`"
    );

    assert_eq!(
        message::<Color>("Color::Rgb(1, 2)"),
        "1:1: Expected tuple variant of 3 elements, found `Color::Rgb(1, 2)`"
    );
    assert_eq!(
        message::<Color>("Color::Red(1)"),
        "1:1: Expected unit variant, found `Color::Red(1)`"
    );
}

#[test]
fn map_errors() {
    assert_eq!(
        message::<std::collections::HashMap<u8, u8>>("map!{\n    1: 2,\n    3: \"a\",\n}"),
        "3:8: Expected u8, found `\"a\"`"
    );
    assert!(
        error::<std::collections::HashMap<u8, u8>>("map!{ 1 2 }")
            .to_string()
            .starts_with("1:9: ")
    );
}
