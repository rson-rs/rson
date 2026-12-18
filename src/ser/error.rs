use std::str::Utf8Error;
use std::{fmt, io};

use serde::ser::Error as SerError;
use thiserror::Error;

pub type RsonSerResult<T> = Result<T, RsonSerError>;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum RsonSerError {
    #[error("IO error: {0}")]
    Io(String),

    #[error("Invalid UTF-8: {0}")]
    Utf8(Utf8Error),

    #[error("Invalid identifier `{0}`")]
    InvalidIdentifier(String),

    #[error("Exceeded recursion limit")]
    ExceededRecursionLimit,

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
