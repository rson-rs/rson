//! Deserialization: the entry points, [`RsonDeBuilder`] and [`RsonDeserializer`].

use std::fmt::{self, Display};
use std::io;
use std::path::Path as FilePath;
use std::rc::Rc;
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
use self::decl::{RsonDecl, RsonFieldsDecl};
use self::error::{RsonDeError, RsonDeErrorKind, RsonDeResult};
use self::loader::{FsLoader, RsonLoader, split_module_path};
use self::package::{RsonPackage, RsonScoped};
use self::parser::{
    RsonParser, expected_func_call_args, ident_is, ident_name, is_expr_path_none, is_map_macro, parse_map_macro,
    some_call_arg,
};
use crate::options::Options;

pub mod accessor;
pub mod decl;
pub mod error;
pub mod loader;
pub mod package;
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

/// Deserializes a value from a file. The file is the entry module of a package rooted at its directory, see
/// [`RsonDeBuilder::from_file`].
pub fn from_file<T: DeserializeOwned>(path: impl AsRef<FilePath>) -> RsonDeResult<T> {
    Options::default().from_file(path)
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
#[derive(Default, Clone)]
pub struct RsonDeBuilder {
    package: RsonPackage,
    options: Options,
    loader: Option<Rc<dyn RsonLoader>>,
}

impl fmt::Debug for RsonDeBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RsonDeBuilder")
            .field("package", &self.package)
            .field("options", &self.options)
            .field("has_loader", &self.loader.is_some())
            .finish()
    }
}

impl RsonDeBuilder {
    /// Creates a builder from an already parsed document.
    pub fn new(parser: RsonParser) -> Self {
        Self::default().with_parser(parser)
    }

    /// Replaces the parsed document. Its `use` statements are not loaded.
    pub fn with_parser(mut self, parser: RsonParser) -> Self {
        self.package = RsonPackage::new(parser, Vec::new());
        self
    }

    /// Sets the options used by the following `from_*` and `deserialize*` calls.
    pub fn with_options(mut self, options: Options) -> Self {
        self.options = options;
        self
    }

    /// Sets the source of the modules named in `use` statements, see [`RsonLoader`].
    pub fn with_loader(mut self, loader: impl RsonLoader + 'static) -> Self {
        self.loader = Some(Rc::new(loader));
        self
    }

    /// Parses a document. With a loader, the document is the root module of the package: `self::name` and
    /// `package::name` are the modules the loader has under `name`.
    pub fn from_str(mut self, input: impl AsRef<str>) -> RsonDeResult<Self> {
        self.package = RsonPackage::load_str(input.as_ref(), Vec::new(), self.loader.as_deref(), &self.options)?;
        Ok(self)
    }

    /// Loads the module at `path` (`user::address`) with the loader and parses it as the entry document.
    pub fn from_module(mut self, path: impl AsRef<str>) -> RsonDeResult<Self> {
        let path = split_module_path(path.as_ref());
        let Some(loader) = self.loader.as_deref() else {
            return Err(RsonDeErrorKind::ModuleNotFound(path.join("::")).into());
        };

        self.package = RsonPackage::load(path, loader, &self.options)?;
        Ok(self)
    }

    /// Parses a file as the entry document of a package rooted at the directory of the file.
    ///
    /// `dir/main.rson` is the module `main`; `use package::user::address::Address;` in it refers to
    /// `dir/user/address.rson`. This replaces the loader with an [`FsLoader`].
    pub fn from_file(mut self, path: impl AsRef<FilePath>) -> RsonDeResult<Self> {
        let path = path.as_ref();
        let name = path.file_stem().and_then(|name| name.to_str());
        let Some(name) = name else {
            return Err(RsonDeErrorKind::ModuleNotFound(path.display().to_string()).into());
        };

        let input = std::fs::read_to_string(path)?;
        let loader = FsLoader::new(path.parent().unwrap_or(FilePath::new("")));
        self.package = RsonPackage::load_str(&input, vec![name.to_string()], Some(&loader), &self.options)?;
        self.loader = Some(Rc::new(loader));
        Ok(self)
    }

    /// The loaded modules.
    pub fn package(&self) -> &RsonPackage {
        &self.package
    }

    /// Deserializes the value of the document, its trailing expression.
    pub fn deserialize<'de, T: Deserialize<'de>>(&self) -> RsonDeResult<T> {
        self.deserialize_seed(std::marker::PhantomData)
    }

    /// Deserializes the value of the document with a [`DeserializeSeed`].
    pub fn deserialize_seed<'de, S: DeserializeSeed<'de>>(&self, seed: S) -> RsonDeResult<S::Value> {
        let deserializer = RsonDeserializer::new(&self.package)?.with_recursion_limit(self.options.recursion_limit);
        self.options
            .with_stack(|| seed.deserialize(deserializer))
            .map_err(|err| deserializer.locate(err, deserializer.current_expr))
    }

    /// Deserializes the value of a variable defined with `let` in the entry document.
    pub fn deserialize_var<'de, T: Deserialize<'de>>(&self, var_name: impl AsRef<str>) -> RsonDeResult<T> {
        let var_name = var_name.as_ref();
        let (module, expr) = self
            .package
            .entry()
            .and_then(|module| Some((module, module.get_var_expr(var_name)?)))
            .ok_or_else(|| RsonDeErrorKind::VarNotFound(var_name.to_string()))?;

        let deserializer = RsonDeserializer::new_with_expr(&self.package, module, expr)
            .with_recursion_limit(self.options.recursion_limit);
        self.options
            .with_stack(|| Deserialize::deserialize(deserializer))
            .map_err(|err| deserializer.locate(err, expr))
    }
}

/// The [`serde::Deserializer`] for one expression of a parsed document.
#[derive(Clone, Copy)]
pub struct RsonDeserializer<'a> {
    package: &'a RsonPackage,
    module: &'a RsonParser,
    current_expr: &'a Expr,
    recursion_left: Option<usize>,
    is_variant_content: bool,
}

impl<'a> RsonDeserializer<'a> {
    /// Creates a deserializer for the value of the entry document of a package.
    pub fn new(package: &'a RsonPackage) -> RsonDeResult<Self> {
        let Some(module) = package.entry().filter(|module| !module.is_empty()) else {
            return Err(RsonDeErrorKind::NoStatements.into());
        };
        let Some(current_expr) = module.return_expr.as_ref() else {
            return Err(RsonDeErrorKind::ReturnExprNotFound.into());
        };

        Ok(Self::new_with_expr(package, module, current_expr))
    }

    /// Creates a deserializer for an expression written in a module of a package.
    pub fn new_with_expr(package: &'a RsonPackage, module: &'a RsonParser, expr: &'a Expr) -> Self {
        Self {
            package,
            module,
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

    /// Creates a deserializer for another expression of the same module at the same nesting level.
    pub fn duplicate_for_expr(&self, expr: &'a Expr) -> Self {
        Self {
            current_expr: expr,
            is_variant_content: false,
            ..*self
        }
    }

    /// Creates a deserializer for a nested expression of the same module, one level deeper.
    pub fn child(&self, expr: &'a Expr) -> RsonDeResult<Self> {
        self.child_scoped(RsonScoped::new(self.module, expr))
    }

    /// Creates a deserializer for a nested expression, which may be written in another module, one level
    /// deeper.
    pub fn child_scoped(&self, scoped: RsonScoped<'a>) -> RsonDeResult<Self> {
        let recursion_left = match self.recursion_left {
            Some(0) => {
                let err = RsonDeError::exceeded_recursion_limit(scoped.expr);
                return Err(err.in_module(&scoped.module.path));
            },
            Some(left) => Some(left - 1),
            None => None,
        };

        Ok(Self {
            module: scoped.module,
            recursion_left,
            ..self.duplicate_for_expr(scoped.expr)
        })
    }

    fn variant_content(mut self) -> Self {
        self.is_variant_content = true;
        self
    }

    /// Follows variables, imported modules, field accesses and parentheses to the expression that holds the
    /// value, and returns a deserializer for it.
    pub fn resolve(self) -> RsonDeResult<Self> {
        let scoped = self
            .package
            .resolve_expr(RsonScoped::new(self.module, self.current_expr))?;

        Ok(Self {
            module: scoped.module,
            current_expr: scoped.expr,
            ..self
        })
    }

    pub(crate) fn locate(&self, err: RsonDeError, node: &impl Spanned) -> RsonDeError {
        err.at(node).in_module(&self.module.path)
    }

    fn labeled<T>(&self, callback: impl FnOnce() -> RsonDeResult<T>) -> RsonDeResult<T> {
        callback().map_err(|err| err.in_module(&self.module.path))
    }

    /// Collects the fields of a struct expression: its own, those taken from `..rest`, and for a bare `..`
    /// the defaults of the declaration of the struct.
    ///
    /// With `expected_fields`, only those fields are taken from the rest and from the defaults. Fields that
    /// the declaration of the struct does not have are an error.
    pub fn resolve_struct_fields(
        &self,
        struct_expr: &'a ExprStruct,
        expected_fields: Option<&[&str]>,
    ) -> RsonDeResult<Vec<(&'a Ident, RsonScoped<'a>)>> {
        let mut found_fields: Vec<(&Ident, RsonScoped)> = Vec::new();
        let mut module = self.module;
        let mut current = struct_expr;

        for depth in 0..MAX_STRUCT_REST_DEPTH {
            let decl = self
                .package
                .find_fields_decl(module, &current.path)
                .filter(|decl| matches!(decl.fields, RsonFieldsDecl::Named(_)));

            for (ident, expr) in named_fields(current) {
                let name = ident_name(ident);
                if let Some(decl) = &decl
                    && decl.fields.field(&name).is_none()
                {
                    let kind = RsonDeErrorKind::UndeclaredField {
                        field: name,
                        decl: path_name(&current.path),
                    };
                    return Err(RsonDeError::spanned(kind, ident).in_module(&module.path));
                }

                if depth == 0 || is_missing_field(&found_fields, expected_fields, &name) {
                    found_fields.push((ident, RsonScoped::new(module, expr)));
                }
            }

            if let Some(rest) = current.rest.as_deref() {
                let is_complete = expected_fields.is_some_and(|fields| {
                    fields
                        .iter()
                        .all(|field| found_fields.iter().any(|(found, _)| ident_is(found, field)))
                });
                if is_complete {
                    return Ok(found_fields);
                }

                let resolved = self.package.resolve_expr(RsonScoped::new(module, rest))?;
                let Expr::Struct(rest_struct) = resolved.expr else {
                    return Err(mismatch("struct", resolved.expr).in_module(&resolved.module.path));
                };
                module = resolved.module;
                current = rest_struct;
                continue;
            }

            if current.dot2_token.is_some()
                && let Some(decl) = decl
                && let RsonFieldsDecl::Named(fields) = decl.fields
            {
                for field in fields {
                    if let Some(default) = &field.default
                        && is_missing_field(&found_fields, expected_fields, &ident_name(&field.name))
                    {
                        found_fields.push((&field.name, RsonScoped::new(decl.module, default)));
                    }
                }
            }
            return Ok(found_fields);
        }

        Err(RsonDeError::exceeded_recursion_limit(struct_expr).in_module(&self.module.path))
    }

    fn check_variant(&self, enum_name: &str, path: &Path) -> RsonDeResult<()> {
        let count = path.segments.len();
        let Some(variant) = path.segments.last() else {
            return Ok(());
        };
        let decl_name = if count > 1 {
            ident_name(&path.segments[count - 2].ident)
        } else {
            enum_name.to_string()
        };
        let variant_name = ident_name(&variant.ident);

        if let Some((_, RsonDecl::Enum(decl))) = self.package.find_decl(self.module, &decl_name)
            && decl.variant(&variant_name).is_none()
        {
            let kind = RsonDeErrorKind::UndeclaredVariant {
                variant: variant_name,
                decl: decl_name,
            };
            return Err(RsonDeError::spanned(kind, &variant.ident));
        }
        Ok(())
    }

    fn visit_variant_map<'de, V: Visitor<'de>>(
        &self,
        expr: &'a Expr,
        path: &Path,
        visitor: V,
    ) -> RsonDeResult<V::Value> {
        self.check_variant("", path)?;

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
        let fields = idents
            .iter()
            .map(|(ident, expr)| (ident, RsonScoped::new(self.module, expr)));

        visitor.visit_map(RsonFieldMapAccessor::new(*self, range_name, fields))
    }
}

fn is_missing_field(found_fields: &[(&Ident, RsonScoped)], expected_fields: Option<&[&str]>, name: &str) -> bool {
    !found_fields.iter().any(|(found, _)| ident_is(found, name))
        && expected_fields.is_none_or(|fields| fields.contains(&name))
}

fn path_name(path: &Path) -> String {
    let names: Vec<_> = path.segments.iter().map(|segment| ident_name(&segment.ident)).collect();
    names.join("::")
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
            let this = self.resolve()?;
            this.labeled(|| visitor.$visit($parse(this.current_expr, $ty)?))
        }
    };
}

impl<'a, 'de> Deserializer<'de> for RsonDeserializer<'a> {
    type Error = RsonDeError;

    fn deserialize_any<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let this = self.resolve()?;
        let expr = this.current_expr;
        this.labeled(|| {
            if this.is_variant_content {
                return match expr {
                    Expr::Call(ExprCall { args, .. }) if args.len() == 1 => {
                        this.child(&args[0])?.deserialize_any(visitor)
                    },
                    Expr::Call(ExprCall { args, .. }) => visitor.visit_seq(RsonSeqAccessor::new(this, args.iter())),
                    Expr::Struct(struct_expr) => {
                        let fields = this.resolve_struct_fields(struct_expr, None)?;
                        visitor.visit_map(RsonFieldMapAccessor::new(this, "", fields))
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
                Expr::Array(array) => visitor.visit_seq(RsonSeqAccessor::new(this, array.elems.iter())),
                Expr::Tuple(tuple) if tuple.elems.is_empty() => visitor.visit_unit(),
                Expr::Tuple(tuple) => visitor.visit_seq(RsonSeqAccessor::new(this, tuple.elems.iter())),
                Expr::Macro(r#macro) if is_map_macro(&r#macro.mac) => this.deserialize_map(visitor),
                Expr::Range(range) => this.visit_range("", range, visitor),
                Expr::Struct(struct_expr) if struct_expr.path.segments.len() > 1 => {
                    this.visit_variant_map(expr, &struct_expr.path, visitor)
                },
                Expr::Struct(struct_expr) => {
                    let fields = this.resolve_struct_fields(struct_expr, None)?;
                    visitor.visit_map(RsonFieldMapAccessor::new(this, "", fields))
                },
                Expr::Call(ExprCall { func, args, .. }) => {
                    if let Some(arg) = some_call_arg(expr) {
                        visitor.visit_some(this.child(arg)?)
                    } else if let Expr::Path(ExprPath { path, .. }) = func.as_ref()
                        && path.segments.len() > 1
                    {
                        this.visit_variant_map(expr, path, visitor)
                    } else if args.len() == 1 {
                        this.child(&args[0])?.deserialize_any(visitor)
                    } else {
                        visitor.visit_seq(RsonSeqAccessor::new(this, args.iter()))
                    }
                },
                Expr::Path(ExprPath { path, .. }) => {
                    if is_expr_path_none(expr) {
                        visitor.visit_none()
                    } else if let Some(segment) = path.segments.last() {
                        if path.segments.len() > 1 {
                            this.check_variant("", path)?;
                        }
                        visitor.visit_string(ident_name(&segment.ident))
                    } else {
                        Err(RsonDeError::unexpected("value", expr))
                    }
                },
                _ => Err(RsonDeError::unexpected("value", expr)),
            }
        })
    }

    fn deserialize_bool<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let this = self.resolve()?;
        let expr = this.current_expr;
        this.labeled(|| match expr {
            Expr::Lit(ExprLit {
                lit: Lit::Bool(lit), ..
            }) => visitor.visit_bool(lit.value),
            _ => Err(mismatch("bool", expr)),
        })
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
        let this = self.resolve()?;
        let expr = this.current_expr;
        this.labeled(|| match expr {
            Expr::Lit(ExprLit {
                lit: Lit::Char(lit), ..
            }) => visitor.visit_char(lit.value()),
            _ => Err(mismatch("char", expr)),
        })
    }

    fn deserialize_str<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let this = self.resolve()?;
        let expr = this.current_expr;
        this.labeled(|| match expr {
            Expr::Lit(ExprLit { lit: Lit::Str(lit), .. }) => visitor.visit_str(&lit.value()),
            _ => Err(mismatch("string", expr)),
        })
    }

    fn deserialize_string<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let this = self.resolve()?;
        let expr = this.current_expr;
        this.labeled(|| match expr {
            Expr::Lit(ExprLit { lit: Lit::Str(lit), .. }) => visitor.visit_string(lit.value()),
            _ => Err(mismatch("string", expr)),
        })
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
        let this = self.resolve()?;
        let expr = this.current_expr;
        this.labeled(|| match expr {
            Expr::Lit(ExprLit {
                lit: Lit::ByteStr(lit), ..
            }) => visitor.visit_byte_buf(lit.value()),
            Expr::Array(_) => this.deserialize_seq(visitor),
            _ => Err(mismatch("bytes", expr)),
        })
    }

    fn deserialize_option<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let this = self.resolve()?;
        let mut expr = this.current_expr;
        this.labeled(|| {
            if is_expr_path_none(expr) {
                visitor.visit_none()
            } else {
                if let Some(arg) = some_call_arg(expr) {
                    expr = arg;
                }
                visitor.visit_some(this.child(expr)?)
            }
        })
    }

    fn deserialize_unit<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let this = self.resolve()?;
        let expr = this.current_expr;
        this.labeled(|| match expr {
            Expr::Tuple(tuple) if tuple.elems.is_empty() => visitor.visit_unit(),
            _ => Err(mismatch("`()`", expr)),
        })
    }

    fn deserialize_unit_struct<V>(self, name: &'static str, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let this = self.resolve()?;
        let expr = this.current_expr;
        this.labeled(|| match expr {
            Expr::Path(ExprPath { path, .. })
                if path.get_ident().map(|ident| ident_is(ident, name)).unwrap_or(false) =>
            {
                visitor.visit_unit()
            },
            _ => Err(RsonDeError::unexpected(format!("unit struct `{name}`"), expr)),
        })
    }

    fn deserialize_newtype_struct<V>(self, name: &'static str, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let this = self.resolve()?;
        let expr = this.current_expr;
        this.labeled(|| {
            if let Some(args) = expected_func_call_args(expr, name, 1) {
                visitor.visit_newtype_struct(this.child(args[0])?)
            } else {
                Err(mismatch(format!("newtype struct `{name}`"), expr))
            }
        })
    }

    fn deserialize_seq<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let this = self.resolve()?;
        let expr = this.current_expr;
        this.labeled(|| match expr {
            Expr::Array(array) => visitor.visit_seq(RsonSeqAccessor::new(this, array.elems.iter())),
            _ => Err(mismatch("array", expr)),
        })
    }

    fn deserialize_tuple<V>(self, len: usize, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let this = self.resolve()?;
        let expr = this.current_expr;
        this.labeled(|| {
            let elems = match expr {
                Expr::Tuple(tuple) => &tuple.elems,
                Expr::Array(array) => &array.elems,
                _ => return Err(mismatch(format!("tuple of {len} elements"), expr)),
            };

            if elems.len() != len {
                return Err(RsonDeError::unexpected(format!("tuple of {len} elements"), expr));
            }
            visitor.visit_seq(RsonSeqAccessor::new(this, elems.iter()))
        })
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
        let this = self.resolve()?;
        let expr = this.current_expr;
        this.labeled(|| {
            if let Some(args) = expected_func_call_args(expr, name, len) {
                visitor.visit_seq(RsonSeqAccessor::new(this, args))
            } else if name.is_empty() {
                Err(mismatch(format!("tuple variant of {len} elements"), expr))
            } else {
                Err(mismatch(format!("tuple struct `{name}` of {len} elements"), expr))
            }
        })
    }

    fn deserialize_map<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        let this = self.resolve()?;
        let expr = this.current_expr;
        this.labeled(|| match expr {
            Expr::Macro(r#macro) if is_map_macro(&r#macro.mac) => {
                let entries = parse_map_macro(&r#macro.mac)?;
                let entries = entries.iter().map(|(key, value)| (key, value));

                visitor.visit_map(RsonMapAccessor::new(this, entries))
            },
            Expr::Tuple(tuple) => visitor.visit_map(RsonMapAccessor::from_pairs(this, tuple.elems.iter())?),
            Expr::Array(array) => visitor.visit_map(RsonMapAccessor::from_pairs(this, array.elems.iter())?),
            Expr::Struct(struct_expr) => {
                let fields = this.resolve_struct_fields(struct_expr, None)?;
                visitor.visit_map(RsonFieldMapAccessor::new(this, "", fields))
            },
            _ => Err(mismatch("map", expr)),
        })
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
        let this = self.resolve()?;
        let expr = this.current_expr;
        this.labeled(|| {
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

                    let found_fields = this.resolve_struct_fields(struct_expr, Some(fields))?;
                    visitor
                        .visit_map(RsonFieldMapAccessor::new(this, name, found_fields))
                        .map_err(|err| if err.span.is_none() { err.with_outer(name) } else { err })
                },
                Expr::Range(range) => this.visit_range(name, range, visitor),
                _ if name.is_empty() => Err(mismatch("struct variant", expr)),
                _ => Err(mismatch(format!("struct `{name}`"), expr)),
            }
        })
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
        let this = self.resolve()?;
        let expr = this.current_expr;
        this.labeled(|| {
            let visit_enum = |visitor: V, path: Option<&Path>| {
                if let Some(path) = path
                    && path.segments.len() > 1
                    && !ident_is(&path.segments[path.segments.len() - 2].ident, name)
                {
                    return Err(RsonDeError::unexpected(format!("enum `{name}`"), expr));
                }

                if let Some(path) = path {
                    this.check_variant(name, path)?;
                }

                let deserializer = this.duplicate_for_expr(expr);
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
        })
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
