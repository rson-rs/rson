use std::fmt::Display;
use std::str::FromStr;

use paste::paste;
use serde::de::Visitor;
use serde::{Deserialize, Deserializer};
use syn::{Expr, ExprCall, ExprLit, ExprPath, ExprStruct, ExprUnary, Ident, Lit, Member, Path, UnOp};

use self::accessor::{RsonEnumAccessor, RsonFieldMapAccessor, RsonMapAccessor, RsonSeqAccessor};
use self::error::{RsonDeError, RsonDeResult};
use self::parser::{RsonParser, expected_func_call_args, is_expr_path_none, is_map_macro, parse_map_macro};

pub mod accessor;
pub mod error;
pub mod parser;

const MAX_STRUCT_REST_DEPTH: usize = 128;

pub fn from_str<'de, T: Deserialize<'de>>(input: &str) -> RsonDeResult<T> {
    builder().from_str(input)?.deserialize()
}

pub fn builder() -> RsonDeBuilder {
    RsonDeBuilder::default()
}

#[derive(Debug, Default, Clone)]
pub struct RsonDeBuilder {
    parser: RsonParser,
}

impl RsonDeBuilder {
    pub fn new(parser: RsonParser) -> Self {
        Self { parser }
    }

    pub fn with_parser(mut self, parser: RsonParser) -> Self {
        self.parser = parser;
        self
    }

    pub fn from_str(mut self, input: impl AsRef<str>) -> RsonDeResult<Self> {
        let parser = RsonParser::from_str(input.as_ref())?;
        self.parser = parser;
        Ok(self)
    }

    pub fn deserialize<'de, T: Deserialize<'de>>(&self) -> RsonDeResult<T> {
        let deserializer = RsonDeserializer::new(&self.parser)?;
        Deserialize::deserialize(deserializer).map_err(|err| err.at(deserializer.current_expr))
    }

    pub fn deserialize_var<'de, T: Deserialize<'de>>(&self, var_name: impl AsRef<str>) -> RsonDeResult<T> {
        let var_name = var_name.as_ref();
        let expr = self
            .parser
            .get_var_expr(var_name)
            .ok_or_else(|| RsonDeError::VarNotFound(var_name.to_string()))?;

        let deserializer = RsonDeserializer::new_with_expr(&self.parser, expr);
        Deserialize::deserialize(deserializer).map_err(|err| err.at(expr))
    }
}

#[derive(Clone, Copy)]
pub struct RsonDeserializer<'a> {
    parser: &'a RsonParser,
    current_expr: &'a Expr,
}

impl<'a> RsonDeserializer<'a> {
    pub fn new(parser: &'a RsonParser) -> RsonDeResult<Self> {
        if parser.is_empty() {
            return Err(RsonDeError::NoStatements);
        }

        let Some(current_expr) = parser.return_expr.as_ref() else {
            return Err(RsonDeError::ReturnExprNotFound);
        };

        Ok(Self { parser, current_expr })
    }

    pub fn new_with_expr(parser: &'a RsonParser, expr: &'a Expr) -> Self {
        Self {
            parser,
            current_expr: expr,
        }
    }

    pub fn duplicate_for_expr(&self, expr: &'a Expr) -> Self {
        Self::new_with_expr(self.parser, expr)
    }

    pub fn resolve_expr(&self, expr: &'a Expr) -> RsonDeResult<&'a Expr> {
        self.parser.resolve_expr(expr)
    }

    pub fn resolve_current_expr(&self) -> RsonDeResult<&'a Expr> {
        self.resolve_expr(self.current_expr)
    }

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

            let is_found = |name: &str| found_fields.iter().any(|(ident, _)| *ident == name);
            if expected_fields.is_some_and(|fields| fields.iter().all(|field| is_found(field))) {
                return Ok(found_fields);
            }

            let expr = self.resolve_expr(rest_expr)?;
            let Expr::Struct(rest_struct) = expr else {
                return Err(mismatch("struct", expr));
            };

            for (ident, expr) in named_fields(rest_struct) {
                if !found_fields.iter().any(|(found, _)| *found == ident)
                    && expected_fields.is_none_or(|fields| fields.iter().any(|field| ident == field))
                {
                    found_fields.push((ident, expr));
                }
            }
            rest = rest_struct.rest.as_deref();
        }

        Err(RsonDeError::parse("Too deep or recursive struct update", struct_expr))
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
    result.map_err(|err| RsonDeError::parse(format!("Invalid {ty} value: {err}"), expr))
}

fn parse_int<T>(expr: &Expr, ty: &str) -> RsonDeResult<T>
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
        Some((negative, Lit::Float(lit))) => parse_number(negative, lit.base10_digits(), ty, expr),
        Some((negative, Lit::Int(lit))) => parse_number(negative, lit.base10_digits(), ty, expr),
        _ => Err(mismatch(ty, expr)),
    }
}

macro_rules! deserialize_number_method {
    ($ty:ident, $parse:ident) => {
        paste! {
            fn [<deserialize_ $ty>]<V>(self, visitor: V) -> Result<V::Value, Self::Error>
            where
                V: Visitor<'de>,
            {
                let expr = self.resolve_current_expr()?;
                visitor.[<visit_ $ty>]($parse(expr, stringify!($ty))?)
            }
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

        if let Some(value) = float_const(expr) {
            return visitor.visit_f64(value);
        }

        match number_lit(expr) {
            Some((false, Lit::Int(_))) => {
                return match parse_int(expr, "u64") {
                    Ok(value) => visitor.visit_u64(value),
                    Err(_) => visitor.visit_u128(parse_int(expr, "u128")?),
                };
            },
            Some((true, Lit::Int(_))) => {
                return match parse_int(expr, "i64") {
                    Ok(value) => visitor.visit_i64(value),
                    Err(_) => visitor.visit_i128(parse_int(expr, "i128")?),
                };
            },
            Some((_, Lit::Float(_))) => return visitor.visit_f64(parse_float(expr, "f64")?),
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
            Expr::Array(array) => visitor.visit_seq(RsonSeqAccessor::new(self.parser, array.elems.iter())),
            Expr::Tuple(tuple) if tuple.elems.is_empty() => visitor.visit_unit(),
            Expr::Tuple(tuple) => visitor.visit_seq(RsonSeqAccessor::new(self.parser, tuple.elems.iter())),
            Expr::Macro(r#macro) if is_map_macro(&r#macro.mac) => self.deserialize_map(visitor),
            Expr::Struct(struct_expr) => {
                let fields = self.resolve_struct_fields(struct_expr, None)?;
                visitor.visit_map(RsonFieldMapAccessor::new(self.parser, fields))
            },
            Expr::Call(ExprCall { args, .. }) => {
                if let Some(args) = expected_func_call_args(expr, "Some", 1) {
                    visitor.visit_some(self.duplicate_for_expr(args[0]))
                } else if args.len() == 1 {
                    self.duplicate_for_expr(&args[0]).deserialize_any(visitor)
                } else {
                    visitor.visit_seq(RsonSeqAccessor::new(self.parser, args.iter()))
                }
            },
            Expr::Path(ExprPath { path, .. }) => {
                if is_expr_path_none(expr) {
                    visitor.visit_none()
                } else if let Some(segment) = path.segments.last() {
                    visitor.visit_string(segment.ident.to_string())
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

    deserialize_number_method!(i8, parse_int);
    deserialize_number_method!(i16, parse_int);
    deserialize_number_method!(i32, parse_int);
    deserialize_number_method!(i64, parse_int);
    deserialize_number_method!(i128, parse_int);

    deserialize_number_method!(u8, parse_int);
    deserialize_number_method!(u16, parse_int);
    deserialize_number_method!(u32, parse_int);
    deserialize_number_method!(u64, parse_int);
    deserialize_number_method!(u128, parse_int);

    deserialize_number_method!(f32, parse_float);
    deserialize_number_method!(f64, parse_float);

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
            if let Some(args) = expected_func_call_args(expr, "Some", 1) {
                expr = args[0];
            }
            let deserializer = self.duplicate_for_expr(expr);
            visitor.visit_some(deserializer)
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
            Expr::Path(ExprPath { path, .. }) if path.get_ident().map(|ident| ident == name).unwrap_or(false) => {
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
            let deserializer = self.duplicate_for_expr(args[0]);

            visitor.visit_newtype_struct(deserializer)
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
            Expr::Array(array) => visitor.visit_seq(RsonSeqAccessor::new(self.parser, array.elems.iter())),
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
        visitor.visit_seq(RsonSeqAccessor::new(self.parser, elems.iter()))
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
            visitor.visit_seq(RsonSeqAccessor::new(self.parser, args))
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

                visitor.visit_map(RsonMapAccessor::new(self.parser, entries))
            },
            Expr::Tuple(tuple) => visitor.visit_map(RsonMapAccessor::from_pairs(self.parser, tuple.elems.iter())?),
            Expr::Array(array) => visitor.visit_map(RsonMapAccessor::from_pairs(self.parser, array.elems.iter())?),
            Expr::Struct(struct_expr) => {
                let fields = self.resolve_struct_fields(struct_expr, None)?;
                visitor.visit_map(RsonFieldMapAccessor::new(self.parser, fields))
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
                            .map(|ident| ident == name)
                            .unwrap_or(false)
                {
                    return Err(RsonDeError::unexpected(format!("struct `{name}`"), expr));
                }

                let found_fields = self.resolve_struct_fields(struct_expr, Some(fields))?;
                visitor.visit_map(RsonFieldMapAccessor::new(self.parser, found_fields))
            },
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
            {
                let enum_name = path.segments[path.segments.len() - 2].ident.to_string();
                if enum_name != name {
                    return Err(RsonDeError::unexpected(format!("enum `{name}`"), expr));
                }
            }

            let deserializer = self.duplicate_for_expr(expr);
            visitor.visit_enum(RsonEnumAccessor::new(deserializer))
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
                let name = path.segments[path.segments.len() - 1].ident.to_string();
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
