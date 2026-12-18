use std::io;

use serde::Serialize;
use serde::de::{Deserialize, DeserializeOwned, DeserializeSeed};

use crate::de::error::RsonDeResult;
use crate::ser::error::RsonSerResult;
use crate::{de, ser};

pub const DEFAULT_RECURSION_LIMIT: usize = 128;

const STACK_BASE_SIZE: usize = 256 * 1024;
const STACK_SIZE_PER_LEVEL: usize = if cfg!(debug_assertions) { 32 * 1024 } else { 12 * 1024 };
const MAX_STACK_SIZE: usize = 1024 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Options {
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
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_recursion_limit(mut self, recursion_limit: usize) -> Self {
        self.recursion_limit = Some(recursion_limit);
        self
    }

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

    pub fn from_str<'de, T: Deserialize<'de>>(&self, input: &str) -> RsonDeResult<T> {
        de::builder().with_options(self.clone()).from_str(input)?.deserialize()
    }

    pub fn from_str_seed<'de, S: DeserializeSeed<'de>>(&self, input: &str, seed: S) -> RsonDeResult<S::Value> {
        de::builder()
            .with_options(self.clone())
            .from_str(input)?
            .deserialize_seed(seed)
    }

    pub fn from_bytes<'de, T: Deserialize<'de>>(&self, input: &[u8]) -> RsonDeResult<T> {
        self.from_str(std::str::from_utf8(input)?)
    }

    pub fn from_reader<R: io::Read, T: DeserializeOwned>(&self, mut reader: R) -> RsonDeResult<T> {
        let mut input = String::new();
        reader.read_to_string(&mut input)?;
        self.from_str(&input)
    }

    pub fn to_string_compact<T: ?Sized + Serialize>(&self, value: &T) -> RsonSerResult<String> {
        ser::compact().with_options(self.clone()).to_string(value)
    }

    pub fn to_string_pretty<T: ?Sized + Serialize>(&self, value: &T) -> RsonSerResult<String> {
        ser::pretty().with_options(self.clone()).to_string(value)
    }

    pub fn to_writer_compact<W: io::Write, T: ?Sized + Serialize>(&self, writer: W, value: &T) -> RsonSerResult<()> {
        ser::compact().with_options(self.clone()).to_writer(writer, value)
    }

    pub fn to_writer_pretty<W: io::Write, T: ?Sized + Serialize>(&self, writer: W, value: &T) -> RsonSerResult<()> {
        ser::pretty().with_options(self.clone()).to_writer(writer, value)
    }
}
