use std::io;
use std::path::Path;

use serde::Serialize;
use serde::de::{Deserialize, DeserializeOwned, DeserializeSeed};

use crate::de::error::RsonDeResult;
use crate::ser::error::RsonSerResult;
use crate::{de, ser};

/// The default value of [`Options::recursion_limit`].
pub const DEFAULT_RECURSION_LIMIT: usize = 128;

const STACK_BASE_SIZE: usize = 256 * 1024;
const STACK_SIZE_PER_LEVEL: usize = if cfg!(debug_assertions) { 32 * 1024 } else { 12 * 1024 };
const MAX_STACK_SIZE: usize = 1024 * 1024 * 1024;

/// Settings shared by deserialization and serialization.
///
/// ```
/// use rson_rs::Options;
///
/// let options = Options::new().with_recursion_limit(16);
/// let value: Vec<u8> = options.from_str("[1, 2]")?;
/// assert_eq!(options.to_string_compact(&value)?, "[1,2]");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Options {
    /// The maximum nesting depth of a document and of a serialized value.
    ///
    /// When the limit is set, parsing and serialization also make sure that the stack is large enough for
    /// that depth. `None` disables both the check and the stack growth, so deeply nested data can overflow
    /// the stack.
    pub recursion_limit: Option<usize>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            recursion_limit: Some(DEFAULT_RECURSION_LIMIT),
        }
    }
}

impl Options {
    /// Creates the default options: a recursion limit of [`DEFAULT_RECURSION_LIMIT`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the maximum nesting depth.
    pub fn with_recursion_limit(mut self, recursion_limit: usize) -> Self {
        self.recursion_limit = Some(recursion_limit);
        self
    }

    /// Removes the nesting limit. Deeply nested data can then overflow the stack.
    pub fn without_recursion_limit(mut self) -> Self {
        self.recursion_limit = None;
        self
    }

    pub(crate) fn with_stack<R>(&self, callback: impl FnOnce() -> R) -> R {
        match self.recursion_limit {
            Some(limit) => {
                let size = limit
                    .saturating_mul(STACK_SIZE_PER_LEVEL)
                    .saturating_add(STACK_BASE_SIZE)
                    .min(MAX_STACK_SIZE);
                stacker::maybe_grow(size, size, callback)
            },
            None => callback(),
        }
    }

    /// Deserializes a value from a string.
    pub fn from_str<'de, T: Deserialize<'de>>(&self, input: &str) -> RsonDeResult<T> {
        de::builder().with_options(self.clone()).from_str(input)?.deserialize()
    }

    /// Deserializes a value from a string with a [`DeserializeSeed`].
    pub fn from_str_seed<'de, S: DeserializeSeed<'de>>(&self, input: &str, seed: S) -> RsonDeResult<S::Value> {
        de::builder()
            .with_options(self.clone())
            .from_str(input)?
            .deserialize_seed(seed)
    }

    /// Deserializes a value from UTF-8 bytes.
    pub fn from_bytes<'de, T: Deserialize<'de>>(&self, input: &[u8]) -> RsonDeResult<T> {
        self.from_str(std::str::from_utf8(input)?)
    }

    /// Reads the whole input and deserializes a value from it.
    pub fn from_reader<R: io::Read, T: DeserializeOwned>(&self, mut reader: R) -> RsonDeResult<T> {
        let mut input = String::new();
        reader.read_to_string(&mut input)?;
        self.from_str(&input)
    }

    /// Deserializes a value from a file, the entry module of a package rooted at its directory.
    pub fn from_file<T: DeserializeOwned>(&self, path: impl AsRef<Path>) -> RsonDeResult<T> {
        de::builder().with_options(self.clone()).from_file(path)?.deserialize()
    }

    /// Serializes a value without whitespace.
    pub fn to_string_compact<T: ?Sized + Serialize>(&self, value: &T) -> RsonSerResult<String> {
        ser::compact().with_options(self.clone()).to_string(value)
    }

    /// Serializes a value with one item per line.
    pub fn to_string_pretty<T: ?Sized + Serialize>(&self, value: &T) -> RsonSerResult<String> {
        ser::pretty().with_options(self.clone()).to_string(value)
    }

    /// Serializes a value into a writer without whitespace.
    pub fn to_writer_compact<W: io::Write, T: ?Sized + Serialize>(&self, writer: W, value: &T) -> RsonSerResult<()> {
        ser::compact().with_options(self.clone()).to_writer(writer, value)
    }

    /// Serializes a value into a writer with one item per line.
    pub fn to_writer_pretty<W: io::Write, T: ?Sized + Serialize>(&self, writer: W, value: &T) -> RsonSerResult<()> {
        ser::pretty().with_options(self.clone()).to_writer(writer, value)
    }
}
