use std::fmt;

use proc_macro2::Span;
use serde::de::Error as DeError;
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
        node.span().into()
    }
}

impl From<Span> for Position {
    fn from(span: Span) -> Self {
        let start = span.start();
        Self {
            line: start.line,
            column: start.column + 1,
        }
    }
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

#[derive(Debug, Error)]
pub enum RsonDeError {
    #[error("Input has no statements")]
    NoStatements,

    #[error("Failed to find return expression")]
    ReturnExprNotFound,

    #[error("Failed to find variable `{0}`")]
    VarNotFound(String),

    #[error("{position}: Unknown variable `{name}`")]
    UnknownVar { name: String, position: Position },

    #[error("{position}: Variable `{name}` is already defined")]
    DuplicateVar { name: String, position: Position },

    #[error("{position}: Unsupported statement `{stmt}`")]
    UnsupportedStmt { stmt: String, position: Position },

    #[error("{position}: Expected {expected}, found `{found}`")]
    UnexpectedExpr {
        expected: String,
        found: String,
        position: Position,
    },

    #[error("{position}: {message}")]
    Parse { message: String, position: Position },

    #[error("{}{message}", position_prefix(.position))]
    Serde {
        message: String,
        position: Option<Position>,
    },
}

impl RsonDeError {
    pub fn unknown_var(ident: &Ident) -> Self {
        Self::UnknownVar {
            name: ident.to_string(),
            position: Position::of(ident),
        }
    }

    pub fn duplicate_var(ident: &Ident) -> Self {
        Self::DuplicateVar {
            name: ident.to_string(),
            position: Position::of(ident),
        }
    }

    pub fn unsupported_stmt(stmt: &Stmt) -> Self {
        Self::UnsupportedStmt {
            stmt: snippet(stmt),
            position: Position::of(stmt),
        }
    }

    pub fn unexpected(expected: impl Into<String>, found: &Expr) -> Self {
        Self::UnexpectedExpr {
            expected: expected.into(),
            found: snippet(found),
            position: Position::of(found),
        }
    }

    pub fn parse(message: impl Into<String>, node: &impl Spanned) -> Self {
        Self::Parse {
            message: message.into(),
            position: Position::of(node),
        }
    }

    pub fn at(mut self, node: &impl Spanned) -> Self {
        if let Self::Serde { position, .. } = &mut self {
            position.get_or_insert_with(|| Position::of(node));
        }
        self
    }

    pub fn position(&self) -> Option<Position> {
        match self {
            Self::NoStatements | Self::ReturnExprNotFound | Self::VarNotFound(_) => None,
            Self::UnknownVar { position, .. }
            | Self::DuplicateVar { position, .. }
            | Self::UnsupportedStmt { position, .. }
            | Self::UnexpectedExpr { position, .. }
            | Self::Parse { position, .. } => Some(*position),
            Self::Serde { position, .. } => *position,
        }
    }
}

impl From<syn::Error> for RsonDeError {
    fn from(err: syn::Error) -> Self {
        Self::Parse {
            message: err.to_string(),
            position: err.span().into(),
        }
    }
}

impl DeError for RsonDeError {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Self::Serde {
            message: msg.to_string(),
            position: None,
        }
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

fn position_prefix(position: &Option<Position>) -> String {
    position.map(|position| format!("{position}: ")).unwrap_or_default()
}
