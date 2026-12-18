use std::str::Utf8Error;
use std::{fmt, io};

use serde::de::{Error as DeError, Expected};
use syn::spanned::Spanned;
use syn::{Expr, Ident, Stmt};
use thiserror::Error;

pub type RsonDeResult<T> = Result<T, RsonDeError>;

const MAX_SNIPPET_LEN: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

impl Position {
    pub fn of(node: &impl Spanned) -> Self {
        Span::of(node).start
    }
}

impl From<proc_macro2::LineColumn> for Position {
    fn from(position: proc_macro2::LineColumn) -> Self {
        Self {
            line: position.line,
            column: position.column + 1,
        }
    }
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: Position,
    pub end: Position,
}

impl Span {
    pub fn of(node: &impl Spanned) -> Self {
        node.span().into()
    }
}

impl From<proc_macro2::Span> for Span {
    fn from(span: proc_macro2::Span) -> Self {
        Self {
            start: span.start().into(),
            end: span.end().into(),
        }
    }
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.start, self.end)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RsonDeError {
    pub kind: RsonDeErrorKind,
    pub span: Option<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum RsonDeErrorKind {
    #[error("IO error: {0}")]
    Io(String),

    #[error("Invalid UTF-8: {0}")]
    Utf8(Utf8Error),

    #[error("Input has no statements")]
    NoStatements,

    #[error("Failed to find return expression")]
    ReturnExprNotFound,

    #[error("Failed to find variable `{0}`")]
    VarNotFound(String),

    #[error("Unknown variable `{0}`")]
    UnknownVar(String),

    #[error("Variable `{0}` is already defined")]
    DuplicateVar(String),

    #[error("Variable `{0}` is defined recursively")]
    RecursiveVar(String),

    #[error("Unsupported statement `{0}`")]
    UnsupportedStmt(String),

    #[error("Expected {expected}, found `{found}`")]
    UnexpectedExpr { expected: String, found: String },

    #[error("No field `{field}` in `{base}`")]
    NoField { field: String, base: String },

    #[error("Invalid {ty} value: {message}")]
    InvalidNumber { ty: String, message: String },

    #[error("{0}")]
    Syntax(String),

    #[error("Exceeded recursion limit")]
    ExceededRecursionLimit,

    #[error("{0}")]
    Message(String),

    #[error("Invalid length {found}, expected {expected}")]
    InvalidLength { expected: String, found: usize },

    #[error("Unknown variant `{found}`{}, {}", Outer("enum", .outer), OneOf(.expected, "variants"))]
    UnknownVariant {
        found: String,
        expected: &'static [&'static str],
        outer: Option<String>,
    },

    #[error("Unknown field `{found}`{}, {}", Outer("struct", .outer), OneOf(.expected, "fields"))]
    UnknownField {
        found: String,
        expected: &'static [&'static str],
        outer: Option<String>,
    },

    #[error("Missing field `{field}`{}", Outer("struct", .outer))]
    MissingField { field: &'static str, outer: Option<String> },

    #[error("Duplicate field `{field}`{}", Outer("struct", .outer))]
    DuplicateField { field: &'static str, outer: Option<String> },
}

impl RsonDeError {
    pub fn new(kind: RsonDeErrorKind, span: Option<Span>) -> Self {
        Self { kind, span }
    }

    pub fn spanned(kind: RsonDeErrorKind, node: &impl Spanned) -> Self {
        Self::new(kind, Some(Span::of(node)))
    }

    pub fn unknown_var(ident: &Ident) -> Self {
        Self::spanned(RsonDeErrorKind::UnknownVar(ident.to_string()), ident)
    }

    pub fn duplicate_var(ident: &Ident) -> Self {
        Self::spanned(RsonDeErrorKind::DuplicateVar(ident.to_string()), ident)
    }

    pub fn unsupported_stmt(stmt: &Stmt) -> Self {
        Self::spanned(RsonDeErrorKind::UnsupportedStmt(snippet(stmt)), stmt)
    }

    pub fn unexpected(expected: impl Into<String>, found: &Expr) -> Self {
        let kind = RsonDeErrorKind::UnexpectedExpr {
            expected: expected.into(),
            found: snippet(found),
        };
        Self::spanned(kind, found)
    }

    pub fn exceeded_recursion_limit(node: &impl Spanned) -> Self {
        Self::spanned(RsonDeErrorKind::ExceededRecursionLimit, node)
    }

    pub fn at(mut self, node: &impl Spanned) -> Self {
        self.span.get_or_insert_with(|| Span::of(node));
        self
    }

    pub fn with_outer(mut self, name: &str) -> Self {
        if let RsonDeErrorKind::UnknownVariant { outer, .. }
        | RsonDeErrorKind::UnknownField { outer, .. }
        | RsonDeErrorKind::MissingField { outer, .. }
        | RsonDeErrorKind::DuplicateField { outer, .. } = &mut self.kind
            && !name.is_empty()
        {
            outer.get_or_insert_with(|| name.to_string());
        }
        self
    }

    pub fn position(&self) -> Option<Position> {
        self.span.map(|span| span.start)
    }
}

impl fmt::Display for RsonDeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.span {
            Some(span) => write!(f, "{}: {}", span.start, self.kind),
            None => self.kind.fmt(f),
        }
    }
}

impl std::error::Error for RsonDeError {}

impl From<RsonDeErrorKind> for RsonDeError {
    fn from(kind: RsonDeErrorKind) -> Self {
        Self::new(kind, None)
    }
}

impl From<syn::Error> for RsonDeError {
    fn from(err: syn::Error) -> Self {
        Self::new(RsonDeErrorKind::Syntax(err.to_string()), Some(err.span().into()))
    }
}

impl From<io::Error> for RsonDeError {
    fn from(err: io::Error) -> Self {
        RsonDeErrorKind::Io(err.to_string()).into()
    }
}

impl From<Utf8Error> for RsonDeError {
    fn from(err: Utf8Error) -> Self {
        RsonDeErrorKind::Utf8(err).into()
    }
}

impl DeError for RsonDeError {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        RsonDeErrorKind::Message(msg.to_string()).into()
    }

    fn invalid_length(len: usize, exp: &dyn Expected) -> Self {
        RsonDeErrorKind::InvalidLength {
            expected: exp.to_string(),
            found: len,
        }
        .into()
    }

    fn unknown_variant(variant: &str, expected: &'static [&'static str]) -> Self {
        RsonDeErrorKind::UnknownVariant {
            found: variant.to_string(),
            expected,
            outer: None,
        }
        .into()
    }

    fn unknown_field(field: &str, expected: &'static [&'static str]) -> Self {
        RsonDeErrorKind::UnknownField {
            found: field.to_string(),
            expected,
            outer: None,
        }
        .into()
    }

    fn missing_field(field: &'static str) -> Self {
        RsonDeErrorKind::MissingField { field, outer: None }.into()
    }

    fn duplicate_field(field: &'static str) -> Self {
        RsonDeErrorKind::DuplicateField { field, outer: None }.into()
    }
}

pub fn snippet(node: &impl Spanned) -> String {
    let text = node.span().source_text().unwrap_or_default();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");

    if text.chars().count() > MAX_SNIPPET_LEN {
        let mut short: String = text.chars().take(MAX_SNIPPET_LEN).collect();
        short.push_str("...");
        short
    } else {
        text
    }
}

struct Outer<'a>(&'static str, &'a Option<String>);

impl fmt::Display for Outer<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.1 {
            Some(name) => write!(f, " in {} `{name}`", self.0),
            None => Ok(()),
        }
    }
}

struct OneOf<'a>(&'a [&'static str], &'static str);

impl fmt::Display for OneOf<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            [] => write!(f, "there are no {}", self.1),
            [one] => write!(f, "expected `{one}`"),
            [first, second] => write!(f, "expected `{first}` or `{second}`"),
            [first, rest @ ..] => {
                write!(f, "expected one of `{first}`")?;
                for name in rest {
                    write!(f, ", `{name}`")?;
                }
                Ok(())
            },
        }
    }
}
