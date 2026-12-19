//! Deserialization: the entry points, [`RsonDeBuilder`] and [`RsonDeserializer`].

use std::fmt::Display;
use std::io;
use std::str::FromStr;

use serde::de::{DeserializeOwned, DeserializeSeed, Visitor};
use serde::{Deserialize, Deserializer};
use syn::spanned::Spanned;
use syn::{
    Expr, ExprCall, ExprLit, ExprPath, ExprRange, ExprStruct, ExprUnary, Ident, Lit, Member, Path, RangeLimits, UnOp,
};

use self::accessor::{
    RsonEnumAccessor, RsonFieldMapAccessor, RsonMapAccessor, RsonSeqAccessor, RsonVariantMapAccessor,
};
use self::error::{RsonDeError, RsonDeErrorKind, RsonDeResult};
use self::parser::{
    RsonParser, expected_func_call_args, ident_is, ident_name, is_expr_path_none, is_map_macro, parse_map_macro,
    some_call_arg,
};
use crate::options::Options;

pub mod accessor;
pub mod error;
pub mod parser;

const MAX_STRUCT_REST_DEPTH: usize = 128;

/// Deserializes a value from a string.
///
/// ```
/// let point: (i32, i32) = rson_rs::from_str("(1, -2)")?;
/// assert_eq!(point, (1, -2));
/// # Ok::<(), rson_rs::RsonDeError>(())
/// ```
pub fn from_str<'de, T: Deserialize<'de>>(input: &str) -> RsonDeResult<T> {
    Options::default().from_str(input)
}

/// Deserializes a value from a string with a [`DeserializeSeed`].
pub fn from_str_seed<'de, S: DeserializeSeed<'de>>(input: &str, seed: S) -> RsonDeResult<S::Value> {
    Options::default().from_str_seed(input, seed)
}

/// Deserializes a value from UTF-8 bytes.
pub fn from_bytes<'de, T: Deserialize<'de>>(input: &[u8]) -> RsonDeResult<T> {
    Options::default().from_bytes(input)
}

/// Reads the whole input and deserializes a value from it.
pub fn from_reader<R: io::Read, T: DeserializeOwned>(reader: R) -> RsonDeResult<T> {
    Options::default().from_reader(reader)
}

/// Creates a [`RsonDeBuilder`].
pub fn builder() -> RsonDeBuilder {
    RsonDeBuilder::default()
}

/// A parsed document, from which the value and the variables can be deserialized any number of times.
///
/// ```
/// let document = rson_rs::de::builder().from_str("let size = (640, 480); [size.0, size.1]")?;
///
/// let size: (u32, u32) = document.deserialize_var("size")?;
/// let list: Vec<u32> = document.deserialize()?;
/// assert_eq!(size, (640, 480));
/// assert_eq!(list, [640, 480]);
/// # Ok::<(), rson_rs::RsonDeError>(())
/// ```
#[derive(Debug, Default, Clone)]
pub struct RsonDeBuilder {
    parser: RsonParser,
    options: Options,
}

impl RsonDeBuilder {
    /// Creates a builder from an already parsed document.
    pub fn new(parser: RsonParser) -> Self {
        Self {
            parser,
            options: Options::default(),
        }
    }

    /// Replaces the parsed document.
    pub fn with_parser(mut self, parser: RsonParser) -> Self {
        self.parser = parser;
        self
    }

    /// Sets the options used by the following [`from_str`](Self::from_str) and `deserialize*` calls.
    pub fn with_options(mut self, options: Options) -> Self {
        self.options = options;
        self
    }

    /// Parses a document.
    pub fn from_str(mut self, input: impl AsRef<str>) -> RsonDeResult<Self> {
        let parser = RsonParser::parse(input.as_ref(), &self.options)?;
        self.parser = parser;
        Ok(self)
    }

    /// Deserializes the value of the document, its trailing expression.
    pub fn deserialize<'de, T: Deserialize<'de>>(&self) -> RsonDeResult<T> {
        self.deserialize_seed(std::marker::PhantomData)
    }

    /// Deserializes the value of the document with a [`DeserializeSeed`].
    pub fn deserialize_seed<'de, S: DeserializeSeed<'de>>(&self, seed: S) -> RsonDeResult<S::Value> {
        let deserializer = RsonDeserializer::new(&self.parser)?.with_recursion_limit(self.options.recursion_limit);
        self.options
            .with_stack(|| seed.deserialize(deserializer))
            .map_err(|err| err.at(deserializer.current_expr))
    }

    /// Deserializes the value of a variable defined with `let`.
    pub fn deserialize_var<'de, T: Deserialize<'de>>(&self, var_name: impl AsRef<str>) -> RsonDeResult<T> {
        let var_name = var_name.as_ref();
        let expr = self
            .parser
            .get_var_expr(var_name)
            .ok_or_else(|| RsonDeErrorKind::VarNotFound(var_name.to_string()))?;

        let deserializer =
            RsonDeserializer::new_with_expr(&self.parser, expr).with_recursion_limit(self.options.recursion_limit);
        self.options
            .with_stack(|| Deserialize::deserialize(deserializer))
            .map_err(|err| err.at(expr))
    }
}

/// The [`serde::Deserializer`] for one expression of a parsed document.
#[derive(Clone, Copy)]
pub struct RsonDeserializer<'a> {
    parser: &'a RsonParser,
    current_expr: &'a Expr,
    recursion_left: Option<usize>,
    is_variant_content: bool,
}

impl<'a> RsonDeserializer<'a> {
    /// Creates a deserializer for the value of the document.
    pub fn new(parser: &'a RsonParser) -> RsonDeResult<Self> {
        if parser.is_empty() {
            return Err(RsonDeErrorKind::NoStatements.into());
        }

        let Some(current_expr) = parser.return_expr.as_ref() else {
            return Err(RsonDeErrorKind::ReturnExprNotFound.into());
        };

        Ok(Self::new_with_expr(parser, current_expr))
    }

    /// Creates a deserializer for an expression of the document.
    pub fn new_with_expr(parser: &'a RsonParser, expr: &'a Expr) -> Self {
        Self {
            parser,
            current_expr: expr,
            recursion_left: Options::default().recursion_limit,
            is_variant_content: false,
        }
    }

    /// Sets how many levels of nested values may still be entered.
    pub fn with_recursion_limit(mut self, recursion_limit: Option<usize>) -> Self {
        self.recursion_left = recursion_limit;
        self
    }

    /// Creates a deserializer for another expression at the same nesting level.
    pub fn duplicate_for_expr(&self, expr: &'a Expr) -> Self {
        Self {
            current_expr: expr,
            is_variant_content: false,
            ..*self
        }
    }

    /// Creates a deserializer for a nested expression, one level deeper.
    pub fn child(&self, expr: &'a Expr) -> RsonDeResult<Self> {
        let recursion_left = match self.recursion_left {
            Some(0) => return Err(RsonDeError::exceeded_recursion_limit(expr)),
            Some(left) => Some(left - 1),
            None => None,
        };

        Ok(Self {
            recursion_left,
            ..self.duplicate_for_expr(expr)
        })
    }

    fn variant_content(mut self) -> Self {
        self.is_variant_content = true;
        self
    }

    /// Follows variables, field accesses and parentheses to the expression that holds the value.
    pub fn resolve_expr(&self, expr: &'a Expr) -> RsonDeResult<&'a Expr> {
        self.parser.resolve_expr(expr)
    }

    /// Resolves the expression of this deserializer, see [`resolve_expr`](Self::resolve_expr).
    pub fn resolve_current_expr(&self) -> RsonDeResult<&'a Expr> {
        self.resolve_expr(self.current_expr)
    }

    /// Collects the fields of a struct expression, including those taken from `..rest`.
    ///
    /// With `expected_fields`, only those fields are taken from the rest.
    pub fn resolve_struct_fields(
        &self,
        struct_expr: &'a ExprStruct,
        expected_fields: Option<&[&str]>,
    ) -> RsonDeResult<Vec<(&'a Ident, &'a Expr)>> {
        let mut found_fields: Vec<_> = named_fields(struct_expr).collect();
        let mut rest = struct_expr.rest.as_deref();

        for _ in 0..MAX_STRUCT_REST_DEPTH {
            let Some(rest_expr) = rest else {
                return Ok(found_fields);
            };

            let is_found = |name: &str| found_fields.iter().any(|(ident, _)| ident_is(ident, name));
            if expected_fields.is_some_and(|fields| fields.iter().all(|field| is_found(field))) {
                return Ok(found_fields);
            }

            let expr = self.resolve_expr(rest_expr)?;
            let Expr::Struct(rest_struct) = expr else {
                return Err(mismatch("struct", expr));
            };

            for (ident, expr) in named_fields(rest_struct) {
                if !found_fields.iter().any(|(found, _)| *found == ident)
                    && expected_fields.is_none_or(|fields| fields.iter().any(|field| ident_is(ident, field)))
                {
                    found_fields.push((ident, expr));
                }
            }
            rest = rest_struct.rest.as_deref();
        }

        Err(RsonDeError::exceeded_recursion_limit(struct_expr))
    }

    fn visit_variant_map<'de, V: Visitor<'de>>(
        &self,
        expr: &'a Expr,
        path: &Path,
        visitor: V,
    ) -> RsonDeResult<V::Value> {
        let variant = path.segments.last().map(|segment| ident_name(&segment.ident));
        match variant {
            Some(variant) => {
                let content = self.child(expr)?.variant_content();
                visitor.visit_map(RsonVariantMapAccessor::new(content, variant))
            },
            None => Err(RsonDeError::unexpected("value", expr)),
        }
    }

    fn visit_range<'de, V: Visitor<'de>>(
        &self,
        name: &str,
        range: &'a ExprRange,
        visitor: V,
    ) -> RsonDeResult<V::Value> {
        let (range_name, fields) = range_fields(range);
        if !name.is_empty() && name != range_name {
            return Err(RsonDeError::spanned(
                RsonDeErrorKind::UnexpectedExpr {
                    expected: format!("struct `{name}`"),
                    found: error::snippet(range),
                },
                range,
            ));
        }

        let idents: Vec<_> = fields
            .iter()
            .map(|(field, expr)| (Ident::new(field, range.span()), *expr))
            .collect();
        let fields = idents.iter().map(|(ident, expr)| (ident, *expr));

        visitor.visit_map(RsonFieldMapAccessor::new(*self, range_name, fields))
    }
}

fn range_fields(range: &ExprRange) -> (&'static str, Vec<(&'static str, &Expr)>) {
    let is_closed = matches!(range.limits, RangeLimits::Closed(_));
    match (range.start.as_deref(), range.end.as_deref(), is_closed) {
        (Some(start), Some(end), false) => ("Range", vec![("start", start), ("end", end)]),
        (Some(start), Some(end), true) => ("RangeInclusive", vec![("start", start), ("end", end)]),
        (Some(start), None, _) => ("RangeFrom", vec![("start", start)]),
        (None, Some(end), false) => ("RangeTo", vec![("end", end)]),
        (None, Some(end), true) => ("RangeToInclusive", vec![("end", end)]),
        (None, None, _) => ("RangeFull", vec![]),
    }
}

fn named_fields(struct_expr: &ExprStruct) -> impl Iterator<Item = (&Ident, &Expr)> {
    struct_expr.fields.iter().filter_map(|field| match &field.member {
        Member::Named(ident) => Some((ident, &field.expr)),
        Member::Unnamed(_) => None,
    })
}

fn mismatch(expected: impl Into<String>, expr: &Expr) -> RsonDeError {
    if let Expr::Path(ExprPath { path, .. }) = expr
        && let Some(ident) = path.get_ident()
        && ident != "None"
    {
        RsonDeError::unknown_var(ident)
    } else {
        RsonDeError::unexpected(expected, expr)
    }
}

fn number_lit(expr: &Expr) -> Option<(bool, &Lit)> {
    match expr {
        Expr::Lit(ExprLit { lit, .. }) => Some((false, lit)),
        Expr::Unary(ExprUnary {
            op: UnOp::Neg(_), expr, ..
        }) => match expr.as_ref() {
            Expr::Lit(ExprLit { lit, .. }) => Some((true, lit)),
            _ => None,
        },
        _ => None,
    }
}

fn parse_number<T>(negative: bool, digits: &str, ty: &str, expr: &Expr) -> RsonDeResult<T>
where
    T: FromStr,
    T::Err: Display,
{
    let result = if negative {
        format!("-{digits}").parse()
    } else {
        digits.parse()
    };
    result.map_err(|err: T::Err| {
        let kind = RsonDeErrorKind::InvalidNumber {
            ty: ty.to_string(),
            message: err.to_string(),
        };
        RsonDeError::spanned(kind, expr)
    })
}

fn is_suffix_allowed(suffix: &str, ty: &str) -> bool {
    suffix.is_empty() || suffix == ty || (suffix == "usize" && ty == "u64") || (suffix == "isize" && ty == "i64")
}

fn parse_int<T>(expr: &Expr, ty: &str) -> RsonDeResult<T>
where
    T: FromStr,
    T::Err: Display,
{
    match number_lit(expr) {
        Some((negative, Lit::Int(lit))) if is_suffix_allowed(lit.suffix(), ty) => {
            parse_number(negative, lit.base10_digits(), ty, expr)
        },
        Some((false, Lit::Byte(lit))) if ty == "u8" => parse_number(false, &lit.value().to_string(), ty, expr),
        _ => Err(mismatch(ty, expr)),
    }
}

fn parse_any_int<T>(expr: &Expr, ty: &str) -> RsonDeResult<T>
where
    T: FromStr,
    T::Err: Display,
{
    match number_lit(expr) {
        Some((negative, Lit::Int(lit))) => parse_number(negative, lit.base10_digits(), ty, expr),
        _ => Err(mismatch(ty, expr)),
    }
}

fn float_const<T: From<f32>>(expr: &Expr) -> Option<T> {
    let Expr::Path(ExprPath { path, qself: None, .. }) = expr else {
        return None;
    };
    if path.segments.len() != 2 || (path.segments[0].ident != "f32" && path.segments[0].ident != "f64") {
        return None;
    }

    let name = &path.segments[1].ident;
    let value = if name == "NAN" {
        f32::NAN
    } else if name == "INFINITY" {
        f32::INFINITY
    } else if name == "NEG_INFINITY" {
        f32::NEG_INFINITY
    } else {
        return None;
    };
    Some(value.into())
}

fn parse_float<T>(expr: &Expr, ty: &str) -> RsonDeResult<T>
where
    T: FromStr + From<f32>,
    T::Err: Display,
{
    if let Some(value) = float_const(expr) {
        return Ok(value);
    }

    match number_lit(expr) {
        Some((negative, Lit::Float(lit))) if is_suffix_allowed(lit.suffix(), ty) => {
            parse_number(negative, lit.base10_digits(), ty, expr)
        },
        Some((negative, Lit::Int(lit))) if lit.suffix().is_empty() || lit.suffix() == ty => {
            parse_number(negative, lit.base10_digits(), ty, expr)
        },
        _ => Err(mismatch(ty, expr)),
    }
}

macro_rules! deserialize_number_method {
    ($method:ident, $visit:ident, $ty:literal, $parse:ident) => {
        fn $method<V>(self, visitor: V) -> Result<V::Value, Self::Error>
        where
            V: Visitor<'de>,
        {
            let expr = self.resolve_current_expr()?;
            visitor.$visit($parse(expr, $ty)?)
        }
    };
}

impl<'a, 'de> Deserializer<'de> for RsonDeserializer<'a> {
    type Error = RsonDeError;

    fn deserialize_any<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let expr = self.resolve_current_expr()?;

        if self.is_variant_content {
            return match expr {
                Expr::Call(ExprCall { args, .. }) if args.len() == 1 => self.child(&args[0])?.deserialize_any(visitor),
                Expr::Call(ExprCall { args, .. }) => visitor.visit_seq(RsonSeqAccessor::new(self, args.iter())),
                Expr::Struct(struct_expr) => {
                    let fields = self.resolve_struct_fields(struct_expr, None)?;
                    visitor.visit_map(RsonFieldMapAccessor::new(self, "", fields))
                },
                _ => Err(RsonDeError::unexpected("enum variant", expr)),
            };
        }

        if let Some(value) = float_const(expr) {
            return visitor.visit_f64(value);
        }

        match number_lit(expr) {
            Some((false, Lit::Int(_))) => {
                return match parse_any_int(expr, "u64") {
                    Ok(value) => visitor.visit_u64(value),
                    Err(_) => visitor.visit_u128(parse_any_int(expr, "u128")?),
                };
            },
            Some((true, Lit::Int(_))) => {
                return match parse_any_int(expr, "i64") {
                    Ok(value) => visitor.visit_i64(value),
                    Err(_) => visitor.visit_i128(parse_any_int(expr, "i128")?),
                };
            },
            Some((negative, Lit::Float(lit))) => {
                return visitor.visit_f64(parse_number(negative, lit.base10_digits(), "f64", expr)?);
            },
            _ => (),
        }

        match expr {
            Expr::Lit(ExprLit { lit, .. }) => match lit {
                Lit::Bool(lit) => visitor.visit_bool(lit.value),
                Lit::Str(lit) => visitor.visit_string(lit.value()),
                Lit::ByteStr(lit) => visitor.visit_byte_buf(lit.value()),
                Lit::Char(lit) => visitor.visit_char(lit.value()),
                Lit::Byte(lit) => visitor.visit_u8(lit.value()),
                _ => Err(RsonDeError::unexpected("value", expr)),
            },
            Expr::Array(array) => visitor.visit_seq(RsonSeqAccessor::new(self, array.elems.iter())),
            Expr::Tuple(tuple) if tuple.elems.is_empty() => visitor.visit_unit(),
            Expr::Tuple(tuple) => visitor.visit_seq(RsonSeqAccessor::new(self, tuple.elems.iter())),
            Expr::Macro(r#macro) if is_map_macro(&r#macro.mac) => self.deserialize_map(visitor),
            Expr::Range(range) => self.visit_range("", range, visitor),
            Expr::Struct(struct_expr) if struct_expr.path.segments.len() > 1 => {
                self.visit_variant_map(expr, &struct_expr.path, visitor)
            },
            Expr::Struct(struct_expr) => {
                let fields = self.resolve_struct_fields(struct_expr, None)?;
                visitor.visit_map(RsonFieldMapAccessor::new(self, "", fields))
            },
            Expr::Call(ExprCall { func, args, .. }) => {
                if let Some(arg) = some_call_arg(expr) {
                    visitor.visit_some(self.child(arg)?)
                } else if let Expr::Path(ExprPath { path, .. }) = func.as_ref()
                    && path.segments.len() > 1
                {
                    self.visit_variant_map(expr, path, visitor)
                } else if args.len() == 1 {
                    self.child(&args[0])?.deserialize_any(visitor)
                } else {
                    visitor.visit_seq(RsonSeqAccessor::new(self, args.iter()))
                }
            },
            Expr::Path(ExprPath { path, .. }) => {
                if is_expr_path_none(expr) {
                    visitor.visit_none()
                } else if let Some(segment) = path.segments.last() {
                    visitor.visit_string(ident_name(&segment.ident))
                } else {
                    Err(RsonDeError::unexpected("value", expr))
                }
            },
            _ => Err(RsonDeError::unexpected("value", expr)),
        }
    }

    fn deserialize_bool<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let expr = self.resolve_current_expr()?;
        match expr {
            Expr::Lit(ExprLit {
                lit: Lit::Bool(lit), ..
            }) => visitor.visit_bool(lit.value),
            _ => Err(mismatch("bool", expr)),
        }
    }

    deserialize_number_method!(deserialize_i8, visit_i8, "i8", parse_int);
    deserialize_number_method!(deserialize_i16, visit_i16, "i16", parse_int);
    deserialize_number_method!(deserialize_i32, visit_i32, "i32", parse_int);
    deserialize_number_method!(deserialize_i64, visit_i64, "i64", parse_int);
    deserialize_number_method!(deserialize_i128, visit_i128, "i128", parse_int);

    deserialize_number_method!(deserialize_u8, visit_u8, "u8", parse_int);
    deserialize_number_method!(deserialize_u16, visit_u16, "u16", parse_int);
    deserialize_number_method!(deserialize_u32, visit_u32, "u32", parse_int);
    deserialize_number_method!(deserialize_u64, visit_u64, "u64", parse_int);
    deserialize_number_method!(deserialize_u128, visit_u128, "u128", parse_int);

    deserialize_number_method!(deserialize_f32, visit_f32, "f32", parse_float);
    deserialize_number_method!(deserialize_f64, visit_f64, "f64", parse_float);

    fn deserialize_char<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let expr = self.resolve_current_expr()?;
        match expr {
            Expr::Lit(ExprLit {
                lit: Lit::Char(lit), ..
            }) => visitor.visit_char(lit.value()),
            _ => Err(mismatch("char", expr)),
        }
    }

    fn deserialize_str<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let expr = self.resolve_current_expr()?;
        match expr {
            Expr::Lit(ExprLit { lit: Lit::Str(lit), .. }) => visitor.visit_str(&lit.value()),
            _ => Err(mismatch("string", expr)),
        }
    }

    fn deserialize_string<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let expr = self.resolve_current_expr()?;
        match expr {
            Expr::Lit(ExprLit { lit: Lit::Str(lit), .. }) => visitor.visit_string(lit.value()),
            _ => Err(mismatch("string", expr)),
        }
    }

    fn deserialize_bytes<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        self.deserialize_byte_buf(visitor)
    }

    fn deserialize_byte_buf<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let expr = self.resolve_current_expr()?;
        match expr {
            Expr::Lit(ExprLit {
                lit: Lit::ByteStr(lit), ..
            }) => visitor.visit_byte_buf(lit.value()),
            Expr::Array(_) => self.deserialize_seq(visitor),
            _ => Err(mismatch("bytes", expr)),
        }
    }

    fn deserialize_option<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let mut expr = self.resolve_current_expr()?;
        if is_expr_path_none(expr) {
            visitor.visit_none()
        } else {
            if let Some(arg) = some_call_arg(expr) {
                expr = arg;
            }
            visitor.visit_some(self.child(expr)?)
        }
    }

    fn deserialize_unit<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let expr = self.resolve_current_expr()?;
        match expr {
            Expr::Tuple(tuple) if tuple.elems.is_empty() => visitor.visit_unit(),
            _ => Err(mismatch("`()`", expr)),
        }
    }

    fn deserialize_unit_struct<V>(self, name: &'static str, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let expr = self.resolve_current_expr()?;
        match expr {
            Expr::Path(ExprPath { path, .. })
                if path.get_ident().map(|ident| ident_is(ident, name)).unwrap_or(false) =>
            {
                visitor.visit_unit()
            },
            _ => Err(RsonDeError::unexpected(format!("unit struct `{name}`"), expr)),
        }
    }

    fn deserialize_newtype_struct<V>(self, name: &'static str, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let expr = self.resolve_current_expr()?;
        if let Some(args) = expected_func_call_args(expr, name, 1) {
            visitor.visit_newtype_struct(self.child(args[0])?)
        } else {
            Err(mismatch(format!("newtype struct `{name}`"), expr))
        }
    }

    fn deserialize_seq<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let expr = self.resolve_current_expr()?;
        match expr {
            Expr::Array(array) => visitor.visit_seq(RsonSeqAccessor::new(self, array.elems.iter())),
            _ => Err(mismatch("array", expr)),
        }
    }

    fn deserialize_tuple<V>(self, len: usize, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let expr = self.resolve_current_expr()?;
        let elems = match expr {
            Expr::Tuple(tuple) => &tuple.elems,
            Expr::Array(array) => &array.elems,
            _ => return Err(mismatch(format!("tuple of {len} elements"), expr)),
        };

        if elems.len() != len {
            return Err(RsonDeError::unexpected(format!("tuple of {len} elements"), expr));
        }
        visitor.visit_seq(RsonSeqAccessor::new(self, elems.iter()))
    }

    fn deserialize_tuple_struct<V>(
        self,
        // name will be "" for enum tuple struct variant
        name: &'static str,
        len: usize,
        visitor: V,
    ) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let expr = self.resolve_current_expr()?;
        if let Some(args) = expected_func_call_args(expr, name, len) {
            visitor.visit_seq(RsonSeqAccessor::new(self, args))
        } else if name.is_empty() {
            Err(mismatch(format!("tuple variant of {len} elements"), expr))
        } else {
            Err(mismatch(format!("tuple struct `{name}` of {len} elements"), expr))
        }
    }

    fn deserialize_map<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let expr = self.resolve_current_expr()?;
        match expr {
            Expr::Macro(r#macro) if is_map_macro(&r#macro.mac) => {
                let entries = parse_map_macro(&r#macro.mac)?;
                let entries = entries.iter().map(|(key, value)| (key, value));

                visitor.visit_map(RsonMapAccessor::new(self, entries))
            },
            Expr::Tuple(tuple) => visitor.visit_map(RsonMapAccessor::from_pairs(self, tuple.elems.iter())?),
            Expr::Array(array) => visitor.visit_map(RsonMapAccessor::from_pairs(self, array.elems.iter())?),
            Expr::Struct(struct_expr) => {
                let fields = self.resolve_struct_fields(struct_expr, None)?;
                visitor.visit_map(RsonFieldMapAccessor::new(self, "", fields))
            },
            _ => Err(mismatch("map", expr)),
        }
    }

    fn deserialize_struct<V>(
        self,
        // name will be "" for enum struct variant
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let expr = self.resolve_current_expr()?;
        match expr {
            Expr::Struct(struct_expr) => {
                if !name.is_empty() // No checking name for enum struct variant
                        && !struct_expr
                            .path
                            .get_ident()
                            .map(|ident| ident_is(ident, name))
                            .unwrap_or(false)
                {
                    return Err(RsonDeError::unexpected(format!("struct `{name}`"), expr));
                }

                let found_fields = self.resolve_struct_fields(struct_expr, Some(fields))?;
                visitor
                    .visit_map(RsonFieldMapAccessor::new(self, name, found_fields))
                    .map_err(|err| if err.span.is_none() { err.with_outer(name) } else { err })
            },
            Expr::Range(range) => self.visit_range(name, range, visitor),
            _ if name.is_empty() => Err(mismatch("struct variant", expr)),
            _ => Err(mismatch(format!("struct `{name}`"), expr)),
        }
    }

    fn deserialize_enum<V>(
        self,
        name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let expr = self.resolve_current_expr()?;

        let visit_enum = |visitor: V, path: Option<&Path>| {
            if let Some(path) = path
                && path.segments.len() > 1
                && !ident_is(&path.segments[path.segments.len() - 2].ident, name)
            {
                return Err(RsonDeError::unexpected(format!("enum `{name}`"), expr));
            }

            let deserializer = self.duplicate_for_expr(expr);
            visitor.visit_enum(RsonEnumAccessor::new(deserializer, name))
        };

        match expr {
            Expr::Path(ExprPath { path, .. }) => visit_enum(visitor, Some(path)),
            Expr::Call(ExprCall { func, .. }) => {
                let path = if let Expr::Path(ExprPath { path, .. }) = func.as_ref() {
                    Some(path)
                } else {
                    None
                };
                visit_enum(visitor, path)
            },
            Expr::Struct(ExprStruct { path, .. }) => visit_enum(visitor, Some(path)),
            Expr::Lit(ExprLit {
                lit: Lit::Str(_) | Lit::ByteStr(_) | Lit::Int(_),
                ..
            }) => visit_enum(visitor, None),
            _ => Err(RsonDeError::unexpected(format!("enum `{name}`"), expr)),
        }
    }

    fn deserialize_identifier<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let visit_path = |visitor: V, path: &Path| {
            if !path.segments.is_empty() {
                let name = ident_name(&path.segments[path.segments.len() - 1].ident);
                Some(visitor.visit_str(name.as_str()))
            } else {
                None
            }
        };

        let expr = self.current_expr;
        let maybe_result = match expr {
            Expr::Path(ExprPath { path, .. }) => visit_path(visitor, path),
            Expr::Call(ExprCall { func, .. }) => {
                if let Expr::Path(ExprPath { path, .. }) = func.as_ref() {
                    visit_path(visitor, path)
                } else {
                    None
                }
            },
            Expr::Struct(ExprStruct { path, .. }) => visit_path(visitor, path),
            Expr::Lit(ExprLit { lit, .. }) => match lit {
                Lit::Str(lit_str) => Some(visitor.visit_str(&lit_str.value())),
                Lit::ByteStr(lit_byte_str) => Some(visitor.visit_bytes(&lit_byte_str.value())),
                Lit::Int(lit_int) => Some(visitor.visit_u64(lit_int.base10_parse()?)),
                _ => None,
            },
            _ => None,
        };

        maybe_result.unwrap_or_else(|| Err(RsonDeError::unexpected("identifier", expr)))
    }

    fn deserialize_ignored_any<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        visitor.visit_unit()
    }
}
