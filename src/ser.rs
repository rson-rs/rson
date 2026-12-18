//! Serialization: the entry points, [`RsonSerBuilder`] and [`RsonSerializer`].

use std::borrow::Cow;
use std::collections::HashMap;
use std::{io, mem};

use serde::ser::{
    SerializeMap, SerializeSeq, SerializeStruct, SerializeStructVariant, SerializeTuple, SerializeTupleStruct,
    SerializeTupleVariant,
};
use serde::{Serialize, Serializer};

use self::error::{RsonSerError, RsonSerResult};
use self::formatter::{CompactFormatter, Formatter, PrettyFormatter};
use self::probe::is_nested_none;
use crate::options::Options;

pub mod error;
pub mod formatter;
mod probe;

const RAW_IDENTIFIERS: &[&str] = &[
    "None", "Some", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "do", "dyn",
    "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "macro",
    "match", "mod", "move", "mut", "override", "priv", "pub", "ref", "return", "static", "struct", "trait", "true",
    "try", "type", "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

const RESERVED_IDENTIFIERS: &[&str] = &["Self", "_", "crate", "self", "super"];

type Location = Vec<String>;

/// Serializes a value without whitespace.
///
/// ```
/// assert_eq!(rson_rs::to_string_compact(&(1, "a"))?, r#"(1,"a")"#);
/// # Ok::<(), rson_rs::RsonSerError>(())
/// ```
pub fn to_string_compact<T: ?Sized + Serialize>(value: &T) -> RsonSerResult<String> {
    compact().to_string(value)
}

/// Serializes a value with one item per line and four spaces of indentation.
///
/// ```
/// assert_eq!(rson_rs::to_string_pretty(&[1, 2])?, "(\n    1,\n    2,\n)");
/// # Ok::<(), rson_rs::RsonSerError>(())
/// ```
pub fn to_string_pretty<T: ?Sized + Serialize>(value: &T) -> RsonSerResult<String> {
    pretty().to_string(value)
}

/// Serializes a value into a writer without whitespace.
pub fn to_writer_compact<W: io::Write, T: ?Sized + Serialize>(writer: W, value: &T) -> RsonSerResult<()> {
    compact().to_writer(writer, value)
}

/// Serializes a value into a writer with one item per line.
pub fn to_writer_pretty<W: io::Write, T: ?Sized + Serialize>(writer: W, value: &T) -> RsonSerResult<()> {
    pretty().to_writer(writer, value)
}

/// Creates a [`RsonSerBuilder`] with a custom formatter.
pub fn builder<F: Formatter + Clone>(formatter: F) -> RsonSerBuilder<F> {
    RsonSerBuilder::with_formatter(formatter)
}

/// Creates a [`RsonSerBuilder`] that writes without whitespace.
pub fn compact() -> RsonSerBuilder<CompactFormatter> {
    RsonSerBuilder::compact()
}

/// Creates a [`RsonSerBuilder`] that writes one item per line.
pub fn pretty<'a>() -> RsonSerBuilder<PrettyFormatter<'a>> {
    RsonSerBuilder::pretty()
}

/// A configured serializer: formatter, options, variables and comments.
///
/// # Locations
///
/// Variables and comments are attached to values by location, the path from the serialized value to the
/// value in question. The components of a path are:
///
/// - the name of a struct field (`"start"` and `"end"` for the bounds of a range);
/// - the index of a sequence element, tuple element or tuple struct field, as a string (`"0"`); the content of a
///   newtype struct or newtype variant is at index `"0"`;
/// - a map key in compact form (`"\"key\""` for the string key `key`), followed by `":"` for the value of that entry.
///
/// The empty path is the serialized value itself.
///
/// Variables and comments are used up by the next `to_string*` or `to_writer*` call.
pub struct RsonSerBuilder<F> {
    formatter: F,
    options: Options,
    vars: HashMap<Location, String>,
    comments: HashMap<Location, String>,
}

impl RsonSerBuilder<CompactFormatter> {
    /// Creates a builder that writes without whitespace.
    pub fn compact() -> Self {
        Self::with_formatter(CompactFormatter)
    }
}

impl RsonSerBuilder<PrettyFormatter<'_>> {
    /// Creates a builder that writes one item per line.
    pub fn pretty() -> Self {
        Self::with_formatter(PrettyFormatter::new())
    }
}

impl<F: Formatter + Clone> RsonSerBuilder<F> {
    /// Creates a builder with a custom formatter.
    pub fn with_formatter(formatter: F) -> Self {
        Self {
            formatter,
            options: Options::default(),
            vars: HashMap::new(),
            comments: HashMap::new(),
        }
    }

    /// Sets the options, see [`Options`].
    pub fn with_options(mut self, options: Options) -> Self {
        self.options = options;
        self
    }

    /// Replaces the values at the given locations with the given text, usually a variable name.
    ///
    /// - If the text equals the name of the struct field it replaces, the field shorthand is written (`city` instead of
    ///   `city: city`).
    /// - A location that ends with `".."` followed by field names omits those fields of the struct at that location and
    ///   writes `..text` instead, or a bare `..` if the text is empty.
    ///
    /// ```
    /// use rson_rs::ser;
    ///
    /// let output = ser::compact()
    ///     .with_vars([(vec!["0"], "first"), (vec!["1", "1"], "name")])
    ///     .to_string(&[(1, "a"), (2, "b")])?;
    /// assert_eq!(output, "(first,(2,name))");
    /// # Ok::<(), rson_rs::RsonSerError>(())
    /// ```
    pub fn with_vars(
        mut self,
        vars: impl IntoIterator<Item = (impl IntoIterator<Item = impl Into<String>>, impl Into<String>)>,
    ) -> Self {
        self.add_vars(vars);
        self
    }

    /// Like [`with_vars`](Self::with_vars), for a builder that is borrowed.
    pub fn add_vars(
        &mut self,
        vars: impl IntoIterator<Item = (impl IntoIterator<Item = impl Into<String>>, impl Into<String>)>,
    ) -> &mut Self {
        self.vars.extend(
            vars.into_iter()
                .map(|(location, value)| (location.into_iter().map(Into::into).collect(), value.into())),
        );
        self
    }

    /// Writes comments before the values at the given locations.
    ///
    /// A comment at a struct field is written before the field name, a comment at the empty location before
    /// the whole output. The pretty formatter writes `//` lines, the compact formatter `/* */`.
    ///
    /// ```
    /// use rson_rs::ser;
    ///
    /// let output = ser::pretty()
    ///     .with_comments([(vec!["1"], "the second one")])
    ///     .to_string(&vec![1, 2])?;
    /// assert_eq!(output, "[\n    1,\n    // the second one\n    2,\n]");
    /// # Ok::<(), rson_rs::RsonSerError>(())
    /// ```
    pub fn with_comments(
        mut self,
        comments: impl IntoIterator<Item = (impl IntoIterator<Item = impl Into<String>>, impl Into<String>)>,
    ) -> Self {
        self.add_comments(comments);
        self
    }

    /// Like [`with_comments`](Self::with_comments), for a builder that is borrowed.
    pub fn add_comments(
        &mut self,
        comments: impl IntoIterator<Item = (impl IntoIterator<Item = impl Into<String>>, impl Into<String>)>,
    ) -> &mut Self {
        self.comments.extend(
            comments
                .into_iter()
                .map(|(location, text)| (location.into_iter().map(Into::into).collect(), text.into())),
        );
        self
    }

    /// Serializes a value to a string.
    pub fn to_string<T: ?Sized + Serialize>(&mut self, value: &T) -> RsonSerResult<String> {
        let mut buf = Vec::new();
        self.to_writer(&mut buf, value)?;

        String::from_utf8(buf).map_err(|err| RsonSerError::Utf8(err.utf8_error()))
    }

    /// Serializes a value as a `let var_name = value;` statement.
    pub fn to_string_var<T: ?Sized + Serialize>(
        &mut self,
        value: &T,
        var_name: impl AsRef<str>,
    ) -> RsonSerResult<String> {
        let mut buf = Vec::new();
        self.to_writer_var(&mut buf, value, var_name)?;

        String::from_utf8(buf).map_err(|err| RsonSerError::Utf8(err.utf8_error()))
    }

    /// Serializes a value into a writer.
    pub fn to_writer<T, W>(&mut self, writer: W, value: &T) -> RsonSerResult<()>
    where
        W: io::Write,
        T: ?Sized + Serialize,
    {
        let options = self.options.clone();
        let mut ser = self.serializer(writer);
        options.with_stack(|| ser.serialize(value))
    }

    /// Serializes a value as a `let var_name = value;` statement into a writer.
    pub fn to_writer_var<T, W>(&mut self, writer: W, value: &T, var_name: impl AsRef<str>) -> RsonSerResult<()>
    where
        W: io::Write,
        T: ?Sized + Serialize,
    {
        let options = self.options.clone();
        let mut ser = self.serializer(writer);
        ser.maybe_write_comment()?;
        ser.begin_let(var_name.as_ref())?;
        options.with_stack(|| ser.serialize_value(value))?;
        ser.end_let()
    }

    fn serializer<W: io::Write>(&mut self, writer: W) -> RsonSerializer<W, F> {
        RsonSerializer::with_formatter(writer, self.formatter.clone())
            .with_options(&self.options)
            .with_vars(mem::take(&mut self.vars))
            .with_comments(mem::take(&mut self.comments))
    }
}

/// The [`serde::Serializer`].
///
/// Prefer [`RsonSerBuilder`]: it also makes sure the stack is large enough for the recursion limit.
pub struct RsonSerializer<W, F = CompactFormatter> {
    writer: W,
    formatter: F,
    vars: HashMap<Location, String>,
    comments: HashMap<Location, String>,
    current_location: Location,
    recursion_left: Option<usize>,
    is_range_bound: bool,
}

impl<W: io::Write> RsonSerializer<W> {
    #[inline]
    /// Creates a serializer that writes without whitespace.
    pub fn new(writer: W) -> Self {
        RsonSerializer::with_formatter(writer, CompactFormatter)
    }
}

impl<'a, W: io::Write> RsonSerializer<W, PrettyFormatter<'a>> {
    #[inline]
    /// Creates a serializer that writes one item per line.
    pub fn pretty(writer: W) -> Self {
        Self::with_formatter(writer, PrettyFormatter::new())
    }
}

impl<W: io::Write, F: Formatter> RsonSerializer<W, F> {
    #[inline]
    /// Creates a serializer with a custom formatter.
    pub fn with_formatter(writer: W, formatter: F) -> Self {
        Self {
            writer,
            formatter,
            vars: HashMap::new(),
            comments: HashMap::new(),
            current_location: Vec::new(),
            recursion_left: Options::default().recursion_limit,
            is_range_bound: false,
        }
    }

    #[inline]
    /// Sets the options, see [`Options`].
    pub fn with_options(mut self, options: &Options) -> Self {
        self.recursion_left = options.recursion_limit;
        self
    }

    #[inline]
    /// Adds variables by location, see [`RsonSerBuilder::with_vars`].
    pub fn with_vars(mut self, vars: impl IntoIterator<Item = (Vec<String>, String)>) -> Self {
        self.vars.extend(vars);
        self
    }

    #[inline]
    /// Adds comments by location, see [`RsonSerBuilder::with_comments`].
    pub fn with_comments(mut self, comments: impl IntoIterator<Item = (Vec<String>, String)>) -> Self {
        self.comments.extend(comments);
        self
    }

    #[inline]
    /// Returns the writer.
    pub fn into_inner(self) -> W {
        self.writer
    }

    #[inline]
    /// Writes the beginning of a `let` statement.
    pub fn begin_let(&mut self, var_name: &str) -> RsonSerResult<()> {
        self.formatter.begin_let(&mut self.writer, var_name)?;
        Ok(())
    }

    #[inline]
    /// Writes the end of a `let` statement.
    pub fn end_let(&mut self) -> RsonSerResult<()> {
        self.formatter.end_let(&mut self.writer)?;
        Ok(())
    }

    #[inline]
    /// The variable attached to the current location.
    pub fn find_var_name(&self) -> Option<&String> {
        self.vars.get(&self.current_location)
    }

    #[inline]
    /// Writes the variable attached to the current location; returns whether there is one.
    pub fn maybe_write_var(&mut self) -> RsonSerResult<bool> {
        if let Some(var) = self.vars.get(&self.current_location) {
            self.writer.write_all(var.as_bytes())?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    #[inline]
    /// Writes the comment attached to the current location, if there is one.
    pub fn maybe_write_comment(&mut self) -> RsonSerResult<()> {
        if let Some(text) = self.comments.get(&self.current_location) {
            self.formatter.write_comment(&mut self.writer, text)?;
        }
        Ok(())
    }

    #[inline]
    /// Writes the comment and then the variable or the value for the current location.
    pub fn serialize<T: ?Sized + Serialize>(&mut self, value: &T) -> RsonSerResult<()> {
        self.maybe_write_comment()?;
        self.serialize_value(value)
    }

    #[inline]
    /// Writes the variable attached to the current location, or else the value.
    pub fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> RsonSerResult<()> {
        if !self.maybe_write_var()? {
            value.serialize(self)?;
        }
        Ok(())
    }

    #[inline]
    /// Writes a name as it is.
    pub fn serialize_name(&mut self, name: impl AsRef<[u8]>) -> RsonSerResult<()> {
        self.writer.write_all(name.as_ref())?;
        Ok(())
    }

    fn serialize_variant_name(&mut self, name: &str, variant: &str) -> RsonSerResult<()> {
        self.formatter
            .write_variant_name(&mut self.writer, &identifier(name)?, &identifier(variant)?)?;
        Ok(())
    }

    fn serialize_newtype_value<T: ?Sized + Serialize>(&mut self, value: &T) -> RsonSerResult<()> {
        self.enter()?;
        self.formatter.begin_newtype(&mut self.writer)?;
        self.current_location.push("0".to_string());
        let result = self.serialize_value(value);
        self.current_location.pop();
        result?;
        self.formatter.end_newtype(&mut self.writer)?;
        self.leave();
        Ok(())
    }

    fn enter(&mut self) -> RsonSerResult<()> {
        if let Some(left) = &mut self.recursion_left {
            if *left == 0 {
                return Err(RsonSerError::ExceededRecursionLimit);
            }
            *left -= 1;
        }
        Ok(())
    }

    fn leave(&mut self) {
        if let Some(left) = &mut self.recursion_left {
            *left += 1;
        }
    }

    #[inline]
    /// The fields to omit from the struct at the current location and the text to write after `..`.
    pub fn get_struct_fields_to_skip(&self) -> (Vec<String>, Option<String>) {
        let mut location = self.current_location.clone();
        location.push("..".to_string());

        for (key, value) in &self.vars {
            if key.starts_with(location.as_slice()) {
                return (
                    key.iter().skip(location.len()).cloned().collect(),
                    if value.is_empty() { None } else { Some(value.clone()) },
                );
            }
        }
        (Default::default(), None)
    }
}

fn identifier(name: &str) -> RsonSerResult<Cow<'_, str>> {
    let mut chars = name.chars();
    let is_valid = chars
        .next()
        .is_some_and(|first| first == '_' || unicode_ident::is_xid_start(first))
        && chars.all(unicode_ident::is_xid_continue);

    if !is_valid || RESERVED_IDENTIFIERS.contains(&name) {
        Err(RsonSerError::InvalidIdentifier(name.to_string()))
    } else if RAW_IDENTIFIERS.contains(&name) {
        Ok(Cow::Owned(format!("r#{name}")))
    } else {
        Ok(Cow::Borrowed(name))
    }
}

struct RangeState {
    name: &'static str,
    operator: &'static str,
    is_started: bool,
    is_operator_written: bool,
    has_parens: bool,
}

fn range_operator(name: &str, len: usize) -> Option<&'static str> {
    match (name, len) {
        ("Range", 2) | ("RangeFrom", 1) | ("RangeTo", 1) => Some(".."),
        ("RangeInclusive", 2) | ("RangeToInclusive", 1) => Some("..="),
        _ => None,
    }
}

impl<'a, W, F> Serializer for &'a mut RsonSerializer<W, F>
where
    W: io::Write,
    F: Formatter,
{
    type Ok = ();
    type Error = RsonSerError;

    type SerializeSeq = RsonCompoundSerializer<'a, W, F>;
    type SerializeTuple = RsonCompoundSerializer<'a, W, F>;
    type SerializeTupleStruct = RsonCompoundSerializer<'a, W, F>;
    type SerializeTupleVariant = RsonCompoundSerializer<'a, W, F>;
    type SerializeMap = RsonCompoundSerializer<'a, W, F>;
    type SerializeStruct = RsonCompoundSerializer<'a, W, F>;
    type SerializeStructVariant = RsonCompoundSerializer<'a, W, F>;

    fn serialize_bool(self, value: bool) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_bool(&mut self.writer, value)?;
        Ok(())
    }

    fn serialize_i8(self, value: i8) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_int(&mut self.writer, i64::from(value))?;
        Ok(())
    }

    fn serialize_i16(self, value: i16) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_int(&mut self.writer, i64::from(value))?;
        Ok(())
    }

    fn serialize_i32(self, value: i32) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_int(&mut self.writer, i64::from(value))?;
        Ok(())
    }

    fn serialize_i64(self, value: i64) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_int(&mut self.writer, value)?;
        Ok(())
    }

    fn serialize_i128(self, value: i128) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_i128(&mut self.writer, value)?;
        Ok(())
    }

    fn serialize_u8(self, value: u8) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_uint(&mut self.writer, u64::from(value))?;
        Ok(())
    }

    fn serialize_u16(self, value: u16) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_uint(&mut self.writer, u64::from(value))?;
        Ok(())
    }

    fn serialize_u32(self, value: u32) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_uint(&mut self.writer, u64::from(value))?;
        Ok(())
    }

    fn serialize_u64(self, value: u64) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_uint(&mut self.writer, value)?;
        Ok(())
    }

    fn serialize_u128(self, value: u128) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_u128(&mut self.writer, value)?;
        Ok(())
    }

    fn serialize_f32(self, value: f32) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_f32(&mut self.writer, value)?;
        Ok(())
    }

    fn serialize_f64(self, value: f64) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_f64(&mut self.writer, value)?;
        Ok(())
    }

    fn serialize_char(self, value: char) -> Result<Self::Ok, Self::Error> {
        write!(self.writer, "{value:?}")?;
        Ok(())
    }

    fn serialize_str(self, value: &str) -> Result<Self::Ok, Self::Error> {
        self.formatter.before_begin_string(&mut self.writer)?;
        write!(self.writer, "{value:?}")?;
        self.formatter.after_end_string(&mut self.writer)?;
        Ok(())
    }

    fn serialize_bytes(self, value: &[u8]) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_byte_string(&mut self.writer, value)?;
        Ok(())
    }

    fn serialize_none(self) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_none(&mut self.writer)?;
        Ok(())
    }

    fn serialize_some<T>(self, value: &T) -> Result<Self::Ok, Self::Error>
    where
        T: ?Sized + serde::Serialize,
    {
        let explicit = is_nested_none(value);
        self.enter()?;
        self.formatter.begin_some(&mut self.writer, explicit)?;
        value.serialize(&mut *self)?;
        self.formatter.end_some(&mut self.writer, explicit)?;
        self.leave();
        Ok(())
    }

    fn serialize_unit(self) -> Result<Self::Ok, Self::Error> {
        self.formatter.write_unit(&mut self.writer)?;
        Ok(())
    }

    fn serialize_unit_struct(self, name: &'static str) -> Result<Self::Ok, Self::Error> {
        self.serialize_name(identifier(name)?.as_ref())?;
        Ok(())
    }

    fn serialize_unit_variant(
        self,
        name: &'static str,
        _variant_index: u32,
        variant: &'static str,
    ) -> Result<Self::Ok, Self::Error> {
        self.serialize_variant_name(name, variant)
    }

    fn serialize_newtype_struct<T>(self, name: &'static str, value: &T) -> Result<Self::Ok, Self::Error>
    where
        T: ?Sized + serde::Serialize,
    {
        self.serialize_name(identifier(name)?.as_ref())?;
        self.serialize_newtype_value(value)
    }

    fn serialize_newtype_variant<T>(
        self,
        name: &'static str,
        variant_index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<Self::Ok, Self::Error>
    where
        T: ?Sized + serde::Serialize,
    {
        self.serialize_unit_variant(name, variant_index, variant)?;
        self.serialize_newtype_value(value)
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        self.enter()?;
        self.formatter.begin_array(&mut self.writer)?;
        Ok(RsonCompoundSerializer::new(self))
    }

    fn serialize_tuple(self, _len: usize) -> Result<Self::SerializeTuple, Self::Error> {
        self.enter()?;
        self.formatter.begin_tuple(&mut self.writer)?;
        Ok(RsonCompoundSerializer::new(self).with_plain_tuple())
    }

    fn serialize_tuple_struct(
        self,
        name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        self.enter()?;
        self.serialize_name(identifier(name)?.as_ref())?;
        self.formatter.begin_tuple(&mut self.writer)?;
        Ok(RsonCompoundSerializer::new(self))
    }

    fn serialize_tuple_variant(
        self,
        name: &'static str,
        variant_index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        self.enter()?;
        self.serialize_unit_variant(name, variant_index, variant)?;
        self.formatter.begin_tuple(&mut self.writer)?;
        Ok(RsonCompoundSerializer::new(self))
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        self.enter()?;
        self.formatter.before_begin_map(&mut self.writer)?;
        self.formatter.begin_struct(&mut self.writer)?;
        Ok(RsonCompoundSerializer::new(self))
    }

    fn serialize_struct(self, name: &'static str, len: usize) -> Result<Self::SerializeStruct, Self::Error> {
        self.enter()?;

        if let Some(operator) = range_operator(name, len) {
            let has_parens = self.is_range_bound;
            return Ok(RsonCompoundSerializer::new(self).with_range(RangeState {
                name,
                operator,
                is_started: false,
                is_operator_written: false,
                has_parens,
            }));
        }

        let mut compound = RsonCompoundSerializer::new(self);
        compound.begin_struct(name)?;
        Ok(compound)
    }

    fn serialize_struct_variant(
        self,
        name: &'static str,
        variant_index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        self.enter()?;
        self.serialize_unit_variant(name, variant_index, variant)?;
        self.formatter.before_begin_struct(&mut self.writer, "")?;
        self.formatter.begin_struct(&mut self.writer)?;

        let (to_skip_fields, rest_var) = self.get_struct_fields_to_skip();
        Ok(RsonCompoundSerializer::new(self).with_rest_struct(to_skip_fields, rest_var))
    }
}

/// The serializer of sequences, tuples, maps and structs.
pub struct RsonCompoundSerializer<'a, W: 'a, F: 'a> {
    ser: &'a mut RsonSerializer<W, F>,
    current_element_index: usize,
    to_skip_struct_fields: Vec<String>,
    rest_struct_var: Option<String>,
    is_plain_tuple: bool,
    range: Option<RangeState>,
}

impl<'a, W, F> RsonCompoundSerializer<'a, W, F>
where
    W: io::Write,
    F: Formatter,
{
    fn new(ser: &'a mut RsonSerializer<W, F>) -> Self {
        Self {
            ser,
            current_element_index: 0,
            to_skip_struct_fields: Vec::new(),
            rest_struct_var: None,
            is_plain_tuple: false,
            range: None,
        }
    }

    fn with_range(mut self, range: RangeState) -> Self {
        self.range = Some(range);
        self
    }

    fn begin_struct(&mut self, name: &'static str) -> RsonSerResult<()> {
        self.ser
            .formatter
            .before_begin_struct(&mut self.ser.writer, &identifier(name)?)?;
        self.ser.formatter.begin_struct(&mut self.ser.writer)?;

        let (to_skip_fields, rest_var) = self.ser.get_struct_fields_to_skip();
        self.to_skip_struct_fields = to_skip_fields;
        self.rest_struct_var = rest_var;
        Ok(())
    }

    fn begin_range(&mut self, first_key: Option<&str>) -> RsonSerResult<()> {
        let Some(range) = &mut self.range else {
            return Ok(());
        };
        if range.is_started {
            return Ok(());
        }

        let expected_key = if range.name.starts_with("RangeTo") {
            "end"
        } else {
            "start"
        };
        if first_key == Some(expected_key) {
            range.is_started = true;
            if range.has_parens {
                self.ser.writer.write_all(b"(")?;
            }
            Ok(())
        } else {
            let name = range.name;
            self.range = None;
            self.begin_struct(name)
        }
    }

    fn serialize_range_bound<T>(&mut self, key: &'static str, value: &T) -> RsonSerResult<()>
    where
        T: ?Sized + Serialize,
    {
        let is_start = match key {
            "start" => true,
            "end" => false,
            _ => return Err(RsonSerError::Message(format!("Unsupported range field `{key}`"))),
        };

        if !is_start {
            self.write_range_operator()?;
        }

        self.locate_next_struct_key(key);
        let was_range_bound = mem::replace(&mut self.ser.is_range_bound, true);
        let result = self.ser.serialize_value(value);
        self.ser.is_range_bound = was_range_bound;
        result?;

        if is_start {
            self.write_range_operator()?;
        }
        Ok(())
    }

    fn write_range_operator(&mut self) -> RsonSerResult<()> {
        if let Some(range) = &mut self.range
            && !range.is_operator_written
        {
            range.is_operator_written = true;
            self.ser.writer.write_all(range.operator.as_bytes())?;
        }
        Ok(())
    }

    fn with_plain_tuple(mut self) -> Self {
        self.is_plain_tuple = true;
        self
    }

    fn with_rest_struct(mut self, to_skip_fields: Vec<String>, rest_var: Option<String>) -> Self {
        self.to_skip_struct_fields = to_skip_fields;
        self.rest_struct_var = rest_var;
        self
    }

    fn locate_next_seq_element(&mut self) {
        self.locate_end_seq_element();
        self.ser.current_location.push(self.current_element_index.to_string());
        self.current_element_index += 1;
    }

    fn locate_end_seq_element(&mut self) {
        if self.current_element_index > 0 {
            self.ser.current_location.pop();
        }
    }

    fn locate_next_map_key<T>(&mut self, key: &T) -> RsonSerResult<()>
    where
        T: ?Sized + Serialize,
    {
        self.locate_end_map_pair();
        self.ser.current_location.push(to_string_compact(key)?);
        self.current_element_index += 1;
        Ok(())
    }

    fn locate_next_map_value(&mut self) {
        self.ser.current_location.push(":".to_string());
    }

    fn locate_end_map_pair(&mut self) {
        if self.current_element_index > 0 {
            if let Some(last) = self.ser.current_location.last()
                && last == ":"
            {
                self.ser.current_location.pop();
            }
            self.ser.current_location.pop();
        }
    }

    fn locate_next_struct_key(&mut self, key: &str) {
        self.locate_end_seq_element();
        self.ser.current_location.push(key.to_string());
        self.current_element_index += 1;
    }
}

impl<'a, W, F> SerializeSeq for RsonCompoundSerializer<'a, W, F>
where
    W: io::Write,
    F: Formatter,
{
    type Ok = ();
    type Error = RsonSerError;

    fn serialize_element<T>(&mut self, value: &T) -> Result<(), Self::Error>
    where
        T: ?Sized + Serialize,
    {
        self.ser
            .formatter
            .begin_array_value(&mut self.ser.writer, self.current_element_index == 0)?;

        self.locate_next_seq_element();
        self.ser.serialize(value)?;

        self.ser.formatter.end_array_value(&mut self.ser.writer)?;
        Ok(())
    }

    fn end(mut self) -> Result<Self::Ok, Self::Error> {
        self.ser.formatter.end_array(&mut self.ser.writer)?;
        self.locate_end_seq_element();
        self.ser.leave();
        Ok(())
    }
}

impl<'a, W, F> SerializeTuple for RsonCompoundSerializer<'a, W, F>
where
    W: io::Write,
    F: Formatter,
{
    type Ok = ();
    type Error = RsonSerError;

    fn serialize_element<T>(&mut self, value: &T) -> Result<(), Self::Error>
    where
        T: ?Sized + Serialize,
    {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(mut self) -> Result<Self::Ok, Self::Error> {
        if self.is_plain_tuple && self.current_element_index == 1 {
            self.ser.formatter.end_single_tuple_value(&mut self.ser.writer)?;
        }
        self.ser.formatter.end_tuple(&mut self.ser.writer)?;
        self.locate_end_seq_element();
        self.ser.leave();
        Ok(())
    }
}

impl<'a, W, F> SerializeTupleStruct for RsonCompoundSerializer<'a, W, F>
where
    W: io::Write,
    F: Formatter,
{
    type Ok = ();
    type Error = RsonSerError;

    fn serialize_field<T>(&mut self, value: &T) -> Result<(), Self::Error>
    where
        T: ?Sized + Serialize,
    {
        SerializeTuple::serialize_element(self, value)
    }

    fn end(self) -> Result<Self::Ok, Self::Error> {
        SerializeTuple::end(self)
    }
}

impl<'a, W, F> SerializeTupleVariant for RsonCompoundSerializer<'a, W, F>
where
    W: io::Write,
    F: Formatter,
{
    type Ok = ();
    type Error = RsonSerError;

    fn serialize_field<T>(&mut self, value: &T) -> Result<(), Self::Error>
    where
        T: ?Sized + Serialize,
    {
        SerializeTuple::serialize_element(self, value)
    }

    fn end(self) -> Result<Self::Ok, Self::Error> {
        SerializeTuple::end(self)
    }
}

impl<'a, W, F> SerializeMap for RsonCompoundSerializer<'a, W, F>
where
    W: io::Write,
    F: Formatter,
{
    type Ok = ();
    type Error = RsonSerError;

    fn serialize_key<T>(&mut self, key: &T) -> Result<(), Self::Error>
    where
        T: ?Sized + Serialize,
    {
        self.ser
            .formatter
            .begin_struct_key(&mut self.ser.writer, self.current_element_index == 0)?;

        self.locate_next_map_key(key)?;
        self.ser.serialize(key)?;

        self.ser.formatter.end_struct_key(&mut self.ser.writer)?;
        Ok(())
    }

    fn serialize_value<T>(&mut self, value: &T) -> Result<(), Self::Error>
    where
        T: ?Sized + Serialize,
    {
        self.ser.formatter.begin_struct_value(&mut self.ser.writer)?;

        self.locate_next_map_value();
        self.ser.serialize_value(value)?;
        self.ser.formatter.end_struct_value(&mut self.ser.writer)?;
        Ok(())
    }

    fn end(mut self) -> Result<Self::Ok, Self::Error> {
        self.ser.formatter.end_struct(&mut self.ser.writer)?;
        self.locate_end_map_pair();
        self.ser.leave();
        Ok(())
    }
}

impl<'a, W, F> SerializeStruct for RsonCompoundSerializer<'a, W, F>
where
    W: io::Write,
    F: Formatter,
{
    type Ok = ();
    type Error = RsonSerError;

    fn serialize_field<T>(&mut self, key: &'static str, value: &T) -> Result<(), Self::Error>
    where
        T: ?Sized + Serialize,
    {
        self.begin_range(Some(key))?;
        if self.range.is_some() {
            return self.serialize_range_bound(key, value);
        }

        if self.to_skip_struct_fields.iter().any(|field| field == key) {
            return Ok(());
        }

        self.ser
            .formatter
            .begin_struct_key(&mut self.ser.writer, self.current_element_index == 0)?;

        self.locate_next_struct_key(key);
        self.ser.maybe_write_comment()?;

        let name = identifier(key)?;
        let var_name = self.ser.find_var_name();
        if var_name.map(|var_name| *var_name != name).unwrap_or(true) {
            self.ser.serialize_name(name.as_ref())?;
            self.ser.formatter.end_struct_key(&mut self.ser.writer)?;
            self.ser.formatter.begin_struct_value(&mut self.ser.writer)?;
        }

        self.ser.serialize_value(value)?;
        self.ser.formatter.end_struct_value(&mut self.ser.writer)?;
        Ok(())
    }

    fn end(mut self) -> Result<Self::Ok, Self::Error> {
        self.begin_range(None)?;
        if let Some(range) = &self.range {
            if range.has_parens {
                self.ser.writer.write_all(b")")?;
            }
            self.locate_end_seq_element();
            self.ser.leave();
            return Ok(());
        }

        if !self.to_skip_struct_fields.is_empty() {
            self.ser.formatter.rest_struct(
                &mut self.ser.writer,
                self.current_element_index == 0,
                self.rest_struct_var.as_deref().unwrap_or(""),
            )?;
        }
        self.ser.formatter.end_struct(&mut self.ser.writer)?;
        self.locate_end_seq_element();
        self.ser.leave();
        Ok(())
    }
}

impl<'a, W, F> SerializeStructVariant for RsonCompoundSerializer<'a, W, F>
where
    W: io::Write,
    F: Formatter,
{
    type Ok = ();
    type Error = RsonSerError;

    fn serialize_field<T>(&mut self, key: &'static str, value: &T) -> Result<(), Self::Error>
    where
        T: ?Sized + Serialize,
    {
        SerializeStruct::serialize_field(self, key, value)
    }

    fn end(self) -> Result<Self::Ok, Self::Error> {
        SerializeStruct::end(self)
    }
}
