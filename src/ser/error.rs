//! Serialization errors.

use std::str::Utf8Error;
use std::{fmt, io};

use serde::ser::Error as SerError;
use thiserror::Error;

/// The result of serialization.
pub type RsonSerResult<T> = Result<T, RsonSerError>;

/// A serialization error.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum RsonSerError {
    /// Writing the output failed.
    #[error("IO error: {0}")]
    Io(String),

    /// A custom formatter produced output that is not valid UTF-8.
    #[error("Invalid UTF-8: {0}")]
    Utf8(Utf8Error),

    /// A struct, enum, variant or field name is not a Rust identifier.
    #[error("Invalid identifier `{0}`")]
    InvalidIdentifier(String),

    /// The value is nested deeper than [`Options::recursion_limit`](crate::Options::recursion_limit).
    #[error("Exceeded recursion limit")]
    ExceededRecursionLimit,

    /// Any other error reported by a `Serialize` implementation.
    #[error("{0}")]
    Message(String),
}

impl From<io::Error> for RsonSerError {
    fn from(err: io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

impl SerError for RsonSerError {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Self::Message(msg.to_string())
    }
}
