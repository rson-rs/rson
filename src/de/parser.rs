use std::collections::{HashMap, HashSet};
use std::ptr;
use std::str::FromStr;

use syn::parse::{Parse, ParseStream, Parser};
use syn::punctuated::Punctuated;
use syn::{Expr, ExprCall, ExprMacro, ExprPath, Local, Macro, Member, Pat, Stmt, StmtMacro, Token};

use crate::de::error::{RsonDeError, RsonDeResult, snippet};

const MAX_RESOLVE_DEPTH: usize = 128;

#[derive(Debug, Default, Clone)]
pub struct RsonParser {
    pub vars: HashMap<String, Box<Expr>>,
    pub return_expr: Option<Expr>,
}

impl FromStr for RsonParser {
    type Err = RsonDeError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let statements = syn::Block::parse_within.parse_str(input)?;
        Self::new(statements)
    }
}

impl RsonParser {
    pub fn new(mut statements: Vec<Stmt>) -> RsonDeResult<Self> {
        let return_expr = match statements.pop() {
            Some(Stmt::Expr(expr, None)) => Some(expr),
            Some(Stmt::Macro(StmtMacro {
                attrs,
                mac,
                semi_token: None,
            })) => Some(Expr::Macro(ExprMacro { attrs, mac })),
            Some(stmt) => {
                statements.push(stmt);
                None
            },
            None => None,
        };

        let mut vars = HashMap::new();

        for stmt in statements {
            match stmt {
                Stmt::Local(Local {
                    pat: Pat::Ident(pat),
                    init: Some(init),
                    ..
                }) if init.diverge.is_none() => {
                    let name = pat.ident.to_string();
                    if vars.contains_key(&name) {
                        return Err(RsonDeError::duplicate_var(&pat.ident));
                    }
                    vars.insert(name, init.expr);
                },
                stmt => return Err(RsonDeError::unsupported_stmt(&stmt)),
            }
        }

        Ok(Self { vars, return_expr })
    }

    pub fn is_empty(&self) -> bool {
        let Self { vars, return_expr } = self;
        vars.is_empty() && return_expr.is_none()
    }

    pub fn get_var_expr(&self, var_name: impl AsRef<str>) -> Option<&Expr> {
        self.vars.get(var_name.as_ref()).map(AsRef::as_ref)
    }

    pub fn resolve_expr<'a>(&'a self, mut expr: &'a Expr) -> RsonDeResult<&'a Expr> {
        for _ in 0..MAX_RESOLVE_DEPTH {
            let resolved = match expr {
                Expr::Field(field) => self.find_field_init_expr(&field.base, &field.member)?,
                Expr::Path(path) => self.find_var_init_expr(expr, &path.path)?,
                Expr::Paren(paren) => &paren.expr,
                Expr::Group(group) => &group.expr,
                _ => return Ok(expr),
            };

            if ptr::eq(resolved, expr) {
                return Ok(expr);
            }
            expr = resolved;
        }

        Err(RsonDeError::parse("Too deep or recursive variable definition", expr))
    }

    pub fn find_field_init_expr<'a>(&'a self, base: &'a Expr, member: &Member) -> RsonDeResult<&'a Expr> {
        let mut state = FindInitState::default();
        self.find_field_init_expr_inner(base, member, &mut state, false)
    }

    fn find_field_init_expr_inner<'a>(
        &'a self,
        base: &'a Expr,
        member: &Member,
        state: &mut FindInitState,
        nested: bool,
    ) -> RsonDeResult<&'a Expr> {
        state.enter(base)?;

        let mut base_init = match base {
            Expr::Field(field) => self.find_field_init_expr_inner(&field.base, &field.member, state, true)?,
            Expr::Path(path) => self.find_var_init_expr_inner(base, &path.path, state, nested)?,
            _ => return Err(RsonDeError::unexpected("variable or field access", base)),
        };

        loop {
            state.enter(base_init)?;

            base_init = match base_init {
                Expr::Field(field) => self.find_field_init_expr_inner(&field.base, &field.member, state, true)?,
                Expr::Path(path) if path.path.segments.len() > 1 || is_expr_path_none(base_init) => {
                    return Ok(base_init);
                },
                Expr::Path(path) => {
                    let init = self.find_var_init_expr_inner(base_init, &path.path, state, true)?;
                    if ptr::eq(init, base_init) {
                        return Err(match path.path.get_ident() {
                            Some(ident) => RsonDeError::unknown_var(ident),
                            None => RsonDeError::unexpected("variable", base_init),
                        });
                    }
                    init
                },
                Expr::Paren(paren) => &paren.expr,
                _ => break,
            };
        }

        let field_init = match (base_init, member) {
            (Expr::Struct(struct_expr), Member::Named(_)) => struct_expr
                .fields
                .iter()
                .find(|field| &field.member == member)
                .map(|field| &field.expr),
            (Expr::Tuple(tuple), Member::Unnamed(index)) => tuple.elems.get(index.index as usize),
            _ => None,
        };

        field_init.ok_or_else(|| {
            let name = match member {
                Member::Named(ident) => ident.to_string(),
                Member::Unnamed(index) => index.index.to_string(),
            };
            RsonDeError::parse(format!("No field `{name}` in `{}`", snippet(base_init)), member)
        })
    }

    pub fn find_var_init_expr<'a>(&'a self, source: &'a Expr, path: &syn::Path) -> RsonDeResult<&'a Expr> {
        let mut state = FindInitState::default();
        self.find_var_init_expr_inner(source, path, &mut state, false)
    }

    fn find_var_init_expr_inner<'a>(
        &'a self,
        source: &'a Expr,
        path: &syn::Path,
        state: &mut FindInitState,
        nested: bool,
    ) -> RsonDeResult<&'a Expr> {
        state.enter(source)?;

        let Some(name) = path.get_ident().map(|ident| ident.to_string()) else {
            // Not a var
            return Ok(source);
        };

        let Some(init) = self.vars.get(&name) else {
            // Not a var
            return Ok(source);
        };

        if !nested {
            if state.watched_names.contains(&name) {
                return Err(RsonDeError::parse(
                    format!("Variable `{name}` is defined recursively"),
                    source,
                ));
            }
            state.watched_names.insert(name);
        }

        let init = init.as_ref();
        match init {
            Expr::Field(field) => self.find_field_init_expr_inner(&field.base, &field.member, state, false),
            Expr::Path(path) => self.find_var_init_expr_inner(init, &path.path, state, false),
            _ => Ok(init),
        }
    }
}

#[derive(Debug, Default)]
pub struct FindInitState {
    pub watched_names: HashSet<String>,
    pub depth: usize,
}

impl FindInitState {
    fn enter(&mut self, expr: &Expr) -> RsonDeResult<()> {
        self.depth += 1;
        if self.depth > MAX_RESOLVE_DEPTH {
            return Err(RsonDeError::parse("Too deep or recursive variable definition", expr));
        }
        Ok(())
    }
}

pub fn is_expr_path_none(expr: &Expr) -> bool {
    if let Expr::Path(ExprPath { path, .. }) = expr {
        path.get_ident().map(|ident| ident == "None").unwrap_or(false)
    } else {
        false
    }
}

pub fn expected_func_call_args(expr: &Expr, name: impl AsRef<str>, args_count: usize) -> Option<Vec<&Expr>> {
    if let Expr::Call(ExprCall { func, args, .. }) = expr
        && let Expr::Path(ExprPath { path, .. }) = func.as_ref()
    {
        let name = name.as_ref();

        if (name.is_empty() // Allow for enum tuple struct variant
                || path
                    .get_ident()
                    .map(|ident| ident == name)
                    .unwrap_or(false))
            && args.len() == args_count
        {
            return Some(args.iter().collect());
        }
    }
    None
}

pub fn is_map_macro(mac: &Macro) -> bool {
    mac.path.get_ident().map(|ident| ident == "map").unwrap_or(false)
}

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
