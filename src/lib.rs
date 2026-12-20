#![doc = include_str!("../README.md")]
#![deny(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented,
        clippy::unreachable
    )
)]

pub mod de;
pub mod options;
pub mod ser;

pub use de::error::{Position, RsonDeError, RsonDeErrorKind, RsonDeResult, Span};
pub use de::{from_bytes, from_file, from_reader, from_str, from_str_seed};
pub use options::Options;
pub use ser::error::{RsonSerError, RsonSerResult};
pub use ser::{to_string_compact, to_string_pretty, to_writer_compact, to_writer_pretty};
