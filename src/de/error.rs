//! Deserialization errors.

use std::str::Utf8Error;
use std::{fmt, io};

use serde::de::{Error as DeError, Expected};
use syn::spanned::Spanned;
use syn::{Expr, Ident, Stmt};
use thiserror::Error;

/// The result of deserialization.
pub type RsonDeResult<T> = Result<T, RsonDeError>;

const MAX_SNIPPET_LEN: usize = 40;

/// A position in a document. Lines and columns start at 1; columns count characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

impl Position {
    /// The position where a syntax node starts.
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

/// A region of a document. `end` is the position right after the last character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: Position,
    pub end: Position,
}

impl Span {
    /// The region covered by a syntax node.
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

/// A deserialization error: what went wrong and where.
///
/// It is displayed as `line:column: message`, or `module:line:column: message` for an error in a named
/// module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RsonDeError {
    pub kind: RsonDeErrorKind,
    /// The part of the document the error refers to, if it refers to one.
    pub span: Option<Span>,
    /// The path of the module the span belongs to (`["user", "address"]`); it is empty for a document that is
    /// not a named module. `None` if the error has no span. It is boxed to keep the error small.
    #[allow(clippy::box_collection)]
    pub module: Option<Box<Vec<String>>>,
}

/// The kind of a [`RsonDeError`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum RsonDeErrorKind {
    /// Reading the input failed.
    #[error("IO error: {0}")]
    Io(String),

    /// The input is not valid UTF-8.
    #[error("Invalid UTF-8: {0}")]
    Utf8(Utf8Error),

    /// The document is empty.
    #[error("Input has no statements")]
    NoStatements,

    /// The document has no trailing expression, only variables.
    #[error("Failed to find return expression")]
    ReturnExprNotFound,

    /// The variable requested with `deserialize_var` is not defined.
    #[error("Failed to find variable `{0}`")]
    VarNotFound(String),

    /// An identifier is used as a value but no variable of that name is defined.
    #[error("Unknown variable `{0}`")]
    UnknownVar(String),

    /// A variable is defined more than once.
    #[error("Variable `{0}` is already defined")]
    DuplicateVar(String),

    /// The definition of a variable depends on the variable itself.
    #[error("Variable `{0}` is defined recursively")]
    RecursiveVar(String),

    /// A statement other than `let name = value;`.
    #[error("Unsupported statement `{0}`")]
    UnsupportedStmt(String),

    /// The value does not fit the type being deserialized.
    #[error("Expected {expected}, found `{found}`")]
    UnexpectedExpr { expected: String, found: String },

    /// A field access (`base.field`) names a field that the value does not have.
    #[error("No field `{field}` in `{base}`")]
    NoField { field: String, base: String },

    /// A number is out of range for its type.
    #[error("Invalid {ty} value: {message}")]
    InvalidNumber { ty: String, message: String },

    /// The input is not valid syntax.
    #[error("{0}")]
    Syntax(String),

    /// A `use` statement names a module that the loader does not have.
    #[error("Module `{0}` not found")]
    ModuleNotFound(String),

    /// A `use` statement names something that is neither a declared type nor a module.
    #[error("No type or module `{item}` in module `{module}`")]
    ItemNotFound { item: String, module: String },

    /// A module is used as a value but its document has no trailing expression.
    #[error("Module `{0}` has no value")]
    NoModuleValue(String),

    /// A type is declared or imported more than once in a module.
    #[error("Name `{0}` is already defined")]
    DuplicateName(String),

    /// A struct value has a field that the declaration of the struct does not have.
    #[error("No field `{field}` in declared struct `{decl}`")]
    UndeclaredField { field: String, decl: String },

    /// An enum value names a variant that the declaration of the enum does not have.
    #[error("No variant `{variant}` in declared enum `{decl}`")]
    UndeclaredVariant { variant: String, decl: String },

    /// The data is nested deeper than [`Options::recursion_limit`](crate::Options::recursion_limit).
    #[error("Exceeded recursion limit")]
    ExceededRecursionLimit,

    /// Any other error reported by a `Deserialize` implementation.
    #[error("{0}")]
    Message(String),

    /// A sequence has the wrong number of elements.
    #[error("Invalid length {found}, expected {expected}")]
    InvalidLength { expected: String, found: usize },

    /// The enum has no such variant.
    #[error("Unknown variant `{found}`{}, {}", Outer("enum", .outer), OneOf(.expected, "variants"))]
    UnknownVariant {
        found: String,
        expected: &'static [&'static str],
        outer: Option<String>,
    },

    /// The struct has no such field and denies unknown fields.
    #[error("Unknown field `{found}`{}, {}", Outer("struct", .outer), OneOf(.expected, "fields"))]
    UnknownField {
        found: String,
        expected: &'static [&'static str],
        outer: Option<String>,
    },

    /// A field without a default is missing.
    #[error("Missing field `{field}`{}", Outer("struct", .outer))]
    MissingField { field: &'static str, outer: Option<String> },

    /// A field is given more than once.
    #[error("Duplicate field `{field}`{}", Outer("struct", .outer))]
    DuplicateField { field: &'static str, outer: Option<String> },
}

impl RsonDeError {
    /// Creates an error.
    pub fn new(kind: RsonDeErrorKind, span: Option<Span>) -> Self {
        Self {
            kind,
            span,
            module: None,
        }
    }

    /// Creates an error that refers to a syntax node.
    pub fn spanned(kind: RsonDeErrorKind, node: &impl Spanned) -> Self {
        Self::new(kind, Some(Span::of(node)))
    }

    /// Creates an [`UnknownVar`](RsonDeErrorKind::UnknownVar) error.
    pub fn unknown_var(ident: &Ident) -> Self {
        Self::spanned(RsonDeErrorKind::UnknownVar(ident.to_string()), ident)
    }

    /// Creates a [`DuplicateVar`](RsonDeErrorKind::DuplicateVar) error.
    pub fn duplicate_var(ident: &Ident) -> Self {
        Self::spanned(RsonDeErrorKind::DuplicateVar(ident.to_string()), ident)
    }

    /// Creates an [`UnsupportedStmt`](RsonDeErrorKind::UnsupportedStmt) error.
    pub fn unsupported_stmt(stmt: &Stmt) -> Self {
        Self::spanned(RsonDeErrorKind::UnsupportedStmt(snippet(stmt)), stmt)
    }

    /// Creates an [`UnexpectedExpr`](RsonDeErrorKind::UnexpectedExpr) error.
    pub fn unexpected(expected: impl Into<String>, found: &Expr) -> Self {
        let kind = RsonDeErrorKind::UnexpectedExpr {
            expected: expected.into(),
            found: snippet(found),
        };
        Self::spanned(kind, found)
    }

    /// Creates an [`ExceededRecursionLimit`](RsonDeErrorKind::ExceededRecursionLimit) error.
    pub fn exceeded_recursion_limit(node: &impl Spanned) -> Self {
        Self::spanned(RsonDeErrorKind::ExceededRecursionLimit, node)
    }

    /// Sets the span to that of a syntax node, unless the error already has one.
    pub fn at(mut self, node: &impl Spanned) -> Self {
        self.span.get_or_insert_with(|| Span::of(node));
        self
    }

    /// Sets the module of the span, unless the error already has one.
    pub fn in_module(mut self, module: &[String]) -> Self {
        if self.module.is_none() && self.span.is_some() {
            self.module = Some(Box::new(module.to_vec()));
        }
        self
    }

    /// Sets the struct or enum name of a field or variant error, unless it already has one.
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

    /// The position where the error starts.
    pub fn position(&self) -> Option<Position> {
        self.span.map(|span| span.start)
    }
}

impl fmt::Display for RsonDeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.module, &self.span) {
            (Some(module), Some(span)) if !module.is_empty() => {
                write!(f, "{}:{}: {}", module.join("::"), span.start, self.kind)
            },
            (_, Some(span)) => write!(f, "{}: {}", span.start, self.kind),
            (_, None) => self.kind.fmt(f),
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

/// The source text of a syntax node on one line, shortened for use in messages.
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
