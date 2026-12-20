//! Parsing of documents and resolution of variables.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::str::FromStr;

use proc_macro2::{Span, TokenStream, TokenTree};
use syn::parse::{Parse, ParseStream, Parser};
use syn::punctuated::Punctuated;
use syn::{Attribute, Expr, ExprCall, ExprPath, Ident, Item, ItemUse, Local, Macro, Pat, Stmt, Token, UseTree};

use super::decl::{RsonDecl, RsonEnumDecl, RsonStructDecl};
use crate::de::error::{RsonDeError, RsonDeErrorKind, RsonDeResult, snippet};
use crate::options::Options;

const NESTING_KEYWORDS: &[&str] = &[
    "as", "async", "await", "box", "break", "const", "continue", "dyn", "else", "for", "if", "impl", "in", "let",
    "loop", "match", "move", "mut", "ref", "return", "static", "unsafe", "while", "yield",
];

/// A parsed document: its variables, declarations, imports and trailing expression.
#[derive(Default, Clone)]
pub struct RsonParser {
    /// The path of the document as a module of its package; empty for a document that is not a named module.
    pub path: Vec<String>,
    /// The expressions of the `let` statements by variable name.
    pub vars: HashMap<String, Box<Expr>>,
    /// The trailing expression, the value of the document.
    pub return_expr: Option<Expr>,
    /// The `struct` and `enum` declarations by name.
    pub decls: HashMap<String, RsonDecl>,
    /// The `use` statements, one entry per imported name.
    pub uses: Vec<RsonUse>,
    /// The imported names with the modules they refer to. Filled when the package is loaded.
    pub imports: HashMap<String, RsonImport>,
}

/// One name imported by a `use` statement.
#[derive(Clone)]
pub struct RsonUse {
    /// The path as written, without the `self` of `path::{self}`.
    pub segments: Vec<Ident>,
    /// Whether the path names a module itself (`path::{self}`).
    pub is_self: bool,
    /// The new name given with `as`.
    pub alias: Option<Ident>,
}

impl RsonUse {
    /// The name under which the import is visible in the document.
    pub fn name(&self) -> Option<&Ident> {
        self.alias.as_ref().or(self.segments.last())
    }
}

/// What an imported name refers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RsonImport {
    /// The path of the module.
    pub module: Vec<String>,
    /// The name of a type declared in the module; `None` if the import is the module itself.
    pub item: Option<String>,
}

impl fmt::Debug for RsonParser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let vars: BTreeMap<_, _> = self
            .vars
            .iter()
            .map(|(name, expr)| (name, snippet(expr.as_ref())))
            .collect();
        let decls: BTreeSet<_> = self.decls.keys().collect();
        let imports: BTreeMap<_, _> = self.imports.iter().collect();

        f.debug_struct("RsonParser")
            .field("path", &self.path)
            .field("vars", &vars)
            .field("return_expr", &self.return_expr.as_ref().map(snippet))
            .field("decls", &decls)
            .field("imports", &imports)
            .finish()
    }
}

impl FromStr for RsonParser {
    type Err = RsonDeError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::parse(input, &Options::default())
    }
}

enum RsonStmt {
    Use(ItemUse),
    Struct(RsonStructDecl),
    Enum(RsonEnumDecl),
    Value(Expr),
    Other(Box<Stmt>),
}

impl RsonParser {
    /// Parses a document, checking its nesting depth against the options.
    pub fn parse(input: &str, options: &Options) -> RsonDeResult<Self> {
        let tokens = TokenStream::from_str(input).map_err(syn::Error::from)?;
        if let Some(limit) = options.recursion_limit {
            check_nesting(tokens.clone(), limit)
                .map_err(|span| RsonDeError::new(RsonDeErrorKind::ExceededRecursionLimit, Some(span.into())))?;
        }

        let statements = options.with_stack(|| parse_statements.parse2(tokens))?;
        Self::new(statements)
    }

    fn new(statements: Vec<RsonStmt>) -> RsonDeResult<Self> {
        let mut parser = Self::default();
        let count = statements.len();

        for (index, stmt) in statements.into_iter().enumerate() {
            match stmt {
                RsonStmt::Use(item) => flatten_use(&item, &mut parser.uses)?,
                RsonStmt::Struct(decl) => parser.add_decl(RsonDecl::Struct(decl))?,
                RsonStmt::Enum(decl) => parser.add_decl(RsonDecl::Enum(decl))?,
                RsonStmt::Value(expr) if index + 1 == count => parser.return_expr = Some(expr),
                RsonStmt::Value(expr) => return Err(RsonDeError::unsupported_stmt(&Stmt::Expr(expr, None))),
                RsonStmt::Other(stmt) => match *stmt {
                    Stmt::Local(Local {
                        pat: Pat::Ident(pat),
                        init: Some(init),
                        ..
                    }) if init.diverge.is_none() => {
                        let name = pat.ident.to_string();
                        if parser.vars.contains_key(&name) {
                            return Err(RsonDeError::duplicate_var(&pat.ident));
                        }
                        parser.vars.insert(name, init.expr);
                    },
                    stmt => return Err(RsonDeError::unsupported_stmt(&stmt)),
                },
            }
        }

        Ok(parser)
    }

    fn add_decl(&mut self, decl: RsonDecl) -> RsonDeResult<()> {
        let name = ident_name(decl.name());
        if self.decls.contains_key(&name) {
            return Err(RsonDeError::spanned(RsonDeErrorKind::DuplicateName(name), decl.name()));
        }
        self.decls.insert(name, decl);
        Ok(())
    }

    /// Whether the document has no statements and no trailing expression.
    pub fn is_empty(&self) -> bool {
        self.vars.is_empty() && self.return_expr.is_none() && self.decls.is_empty() && self.uses.is_empty()
    }

    /// The expression of a variable.
    pub fn get_var_expr(&self, var_name: impl AsRef<str>) -> Option<&Expr> {
        self.vars.get(var_name.as_ref()).map(AsRef::as_ref)
    }

    /// The path of the document as a module (`user::address`); `None` for a document that is not a named
    /// module.
    pub fn label(&self) -> Option<String> {
        if self.path.is_empty() {
            None
        } else {
            Some(self.path.join("::"))
        }
    }
}

fn parse_statements(input: ParseStream) -> syn::Result<Vec<RsonStmt>> {
    let mut statements = Vec::new();

    while !input.is_empty() {
        input.call(Attribute::parse_outer)?;

        let stmt = if input.peek(Token![use]) {
            RsonStmt::Use(input.parse()?)
        } else if input.peek(Token![struct]) {
            RsonStmt::Struct(input.parse()?)
        } else if input.peek(Token![enum]) {
            RsonStmt::Enum(input.parse()?)
        } else if input.peek(Token![let]) || is_item_start(input) {
            RsonStmt::Other(Box::new(input.parse()?))
        } else {
            let expr: Expr = input.parse()?;
            if input.peek(Token![;]) {
                RsonStmt::Other(Box::new(Stmt::Expr(expr, Some(input.parse()?))))
            } else if input.is_empty() {
                RsonStmt::Value(expr)
            } else {
                return Err(input.error("unexpected token, expected `;`"));
            }
        };
        statements.push(stmt);
    }

    Ok(statements)
}

fn is_item_start(input: ParseStream) -> bool {
    input.peek(Token![fn])
        || input.peek(Token![mod])
        || input.peek(Token![const])
        || input.peek(Token![static])
        || input.peek(Token![impl])
        || input.peek(Token![trait])
        || input.peek(Token![type])
        || input.peek(Token![extern])
        || input.peek(Token![pub])
        || input.peek(Token![unsafe])
        || input.peek(Token![async])
        || input.peek(Token![macro])
}

fn flatten_use(item: &ItemUse, uses: &mut Vec<RsonUse>) -> RsonDeResult<()> {
    fn flatten(tree: &UseTree, prefix: &mut Vec<Ident>, uses: &mut Vec<RsonUse>) -> bool {
        let mut leaf = |ident: &Ident, alias: Option<&Ident>, prefix: &[Ident]| {
            let mut segments = prefix.to_vec();
            let is_self = ident == "self" && !segments.is_empty();
            if !is_self {
                segments.push(ident.clone());
            }
            uses.push(RsonUse {
                segments,
                is_self,
                alias: alias.cloned(),
            });
        };

        match tree {
            UseTree::Path(path) => {
                prefix.push(path.ident.clone());
                let is_supported = flatten(&path.tree, prefix, uses);
                prefix.pop();
                is_supported
            },
            UseTree::Name(name) => {
                leaf(&name.ident, None, prefix);
                true
            },
            UseTree::Rename(rename) => {
                leaf(&rename.ident, Some(&rename.rename), prefix);
                true
            },
            UseTree::Group(group) => group.items.iter().all(|tree| flatten(tree, prefix, uses)),
            UseTree::Glob(_) => false,
        }
    }

    if item.leading_colon.is_none() && flatten(&item.tree, &mut Vec::new(), uses) {
        Ok(())
    } else {
        Err(RsonDeError::unsupported_stmt(&Stmt::Item(Item::Use(item.clone()))))
    }
}

/// Whether the expression is `None`.
pub fn is_expr_path_none(expr: &Expr) -> bool {
    if let Expr::Path(ExprPath { path, .. }) = expr {
        path.get_ident().map(|ident| ident == "None").unwrap_or(false)
    } else {
        false
    }
}

/// The name of an identifier without the `r#` prefix.
pub fn ident_name(ident: &Ident) -> String {
    let name = ident.to_string();
    match name.strip_prefix("r#") {
        Some(unraw) => unraw.to_string(),
        None => name,
    }
}

/// Whether an identifier, raw or not, is `name`.
pub fn ident_is(ident: &Ident, name: &str) -> bool {
    ident == name || ident_name(ident) == name
}

/// The arguments of `name(...)` if the expression is such a call with `args_count` arguments.
///
/// An empty `name` matches any callee.
pub fn expected_func_call_args(expr: &Expr, name: impl AsRef<str>, args_count: usize) -> Option<Vec<&Expr>> {
    if let Expr::Call(ExprCall { func, args, .. }) = expr
        && let Expr::Path(ExprPath { path, .. }) = func.as_ref()
    {
        let name = name.as_ref();

        if (name.is_empty() // Allow for enum tuple struct variant
                || path
                    .get_ident()
                    .map(|ident| ident_is(ident, name))
                    .unwrap_or(false))
            && args.len() == args_count
        {
            return Some(args.iter().collect());
        }
    }
    None
}

/// The argument of `Some(...)`.
pub fn some_call_arg(expr: &Expr) -> Option<&Expr> {
    if let Expr::Call(ExprCall { func, args, .. }) = expr
        && let Expr::Path(ExprPath { path, .. }) = func.as_ref()
        && path.get_ident().map(|ident| ident == "Some").unwrap_or(false)
        && args.len() == 1
    {
        return args.first();
    }
    None
}

fn check_nesting(tokens: TokenStream, limit: usize) -> Result<usize, Span> {
    let mut max_depth = 0;
    let mut weight = 0;
    let mut groups = 0;
    let mut max_group_depth = 0;

    for token in tokens {
        match &token {
            TokenTree::Punct(punct) => match punct.as_char() {
                ',' | ';' => {
                    weight = 0;
                    groups = 0;
                    max_group_depth = 0;
                },
                ':' => (),
                _ => weight += 1,
            },
            TokenTree::Ident(ident) => {
                if NESTING_KEYWORDS.iter().any(|keyword| ident == keyword) {
                    weight += 1;
                }
            },
            TokenTree::Group(group) => {
                if limit == 0 {
                    return Err(group.span_open());
                }
                let group_depth = check_nesting(group.stream(), limit - 1)? + 1;

                groups += 1;
                max_group_depth = max_group_depth.max(group_depth);
            },
            TokenTree::Literal(_) => (),
        }

        let depth = weight + groups.max(1) - 1 + max_group_depth;
        if depth > limit {
            return Err(token.span());
        }
        max_depth = max_depth.max(depth);
    }

    Ok(max_depth)
}

/// Whether the macro is `map!`.
pub fn is_map_macro(mac: &Macro) -> bool {
    mac.path.get_ident().map(|ident| ident == "map").unwrap_or(false)
}

/// Parses the `key: value` entries of a `map!` macro.
pub fn parse_map_macro(mac: &Macro) -> RsonDeResult<Vec<(Expr, Expr)>> {
    let entries = mac.parse_body_with(Punctuated::<MapEntry, Token![,]>::parse_terminated)?;
    Ok(entries.into_iter().map(|entry| (entry.key, entry.value)).collect())
}

struct MapEntry {
    key: Expr,
    value: Expr,
}

impl Parse for MapEntry {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let key = input.parse()?;
        input.parse::<Token![:]>()?;
        let value = input.parse()?;
        Ok(Self { key, value })
    }
}
