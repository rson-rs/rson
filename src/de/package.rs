//! A package: the modules reachable from a document, and the resolution of names across them.

use std::collections::{HashMap, HashSet};
use std::ptr;

use syn::{Expr, Ident, Member, Path};

use super::decl::{RsonDecl, RsonFieldsDecl};
use super::error::{RsonDeError, RsonDeErrorKind, RsonDeResult, snippet};
use super::loader::RsonLoader;
use super::parser::{RsonImport, RsonParser, RsonUse, ident_name, is_expr_path_none};
use crate::options::Options;

const MAX_RESOLVE_DEPTH: usize = 128;
const MAX_MODULE_DEPTH: usize = 128;

/// The entry document and the modules it imports, directly or through other modules.
#[derive(Debug, Default, Clone)]
pub struct RsonPackage {
    modules: HashMap<Vec<String>, RsonParser>,
    entry: Vec<String>,
}

/// An expression together with the module it is written in.
#[derive(Clone, Copy)]
pub struct RsonScoped<'a> {
    pub module: &'a RsonParser,
    pub expr: &'a Expr,
}

impl<'a> RsonScoped<'a> {
    pub fn new(module: &'a RsonParser, expr: &'a Expr) -> Self {
        Self { module, expr }
    }

    fn error(&self, err: RsonDeError) -> RsonDeError {
        err.in_module(&self.module.path)
    }
}

/// The declared fields of a struct or variant, with the module of the declaration.
#[derive(Clone, Copy)]
pub struct RsonScopedFields<'a> {
    pub module: &'a RsonParser,
    pub fields: &'a RsonFieldsDecl,
}

struct Loading<'l> {
    loader: Option<&'l dyn RsonLoader>,
    options: &'l Options,
}

impl RsonPackage {
    /// Creates a package from a parsed document, which becomes the entry module at `path`. Its imports are
    /// not loaded.
    pub fn new(mut parser: RsonParser, path: Vec<String>) -> Self {
        parser.path = path.clone();
        Self {
            modules: HashMap::from([(path.clone(), parser)]),
            entry: path,
        }
    }

    /// Parses `input` as the entry module at `path` and loads the modules it imports.
    pub fn load_str(
        input: &str,
        path: Vec<String>,
        loader: Option<&dyn RsonLoader>,
        options: &Options,
    ) -> RsonDeResult<Self> {
        let mut package = Self {
            modules: HashMap::new(),
            entry: path.clone(),
        };
        let loading = Loading { loader, options };

        package.add_module(path, input, &loading, 0)?;
        Ok(package)
    }

    /// Loads the entry module at `path` and the modules it imports.
    pub fn load(path: Vec<String>, loader: &dyn RsonLoader, options: &Options) -> RsonDeResult<Self> {
        let Some(input) = loader.load(&path)? else {
            return Err(RsonDeErrorKind::ModuleNotFound(path.join("::")).into());
        };
        Self::load_str(&input, path, Some(loader), options)
    }

    /// The entry module.
    pub fn entry(&self) -> Option<&RsonParser> {
        self.modules.get(&self.entry)
    }

    /// The module at `path`.
    pub fn module(&self, path: &[String]) -> Option<&RsonParser> {
        self.modules.get(path)
    }

    /// The paths of all loaded modules.
    pub fn module_paths(&self) -> impl Iterator<Item = &[String]> {
        self.modules.keys().map(Vec::as_slice)
    }

    fn add_module(&mut self, path: Vec<String>, input: &str, loading: &Loading, depth: usize) -> RsonDeResult<()> {
        let mut parser = RsonParser::parse(input, loading.options).map_err(|err| err.in_module(&path))?;
        parser.path = path.clone();
        let uses = parser.uses.clone();
        self.modules.insert(path.clone(), parser);

        let mut imports = HashMap::new();
        for item in &uses {
            let (name, import) = self
                .link(&path, item, loading, depth)
                .map_err(|err| err.in_module(&path))?;

            let is_duplicate = imports.contains_key(&name)
                || self.modules.get(&path).is_some_and(|module| {
                    if import.item.is_some() {
                        module.decls.contains_key(&name)
                    } else {
                        module.vars.contains_key(&name)
                    }
                });
            if is_duplicate {
                let node = item.name().unwrap_or(&item.segments[0]);
                return Err(RsonDeError::spanned(RsonDeErrorKind::DuplicateName(name), node).in_module(&path));
            }
            imports.insert(name, import);
        }

        if let Some(module) = self.modules.get_mut(&path) {
            module.imports = imports;
        }
        Ok(())
    }

    fn ensure_loaded(&mut self, path: &[String], loading: &Loading, depth: usize) -> RsonDeResult<bool> {
        if self.modules.contains_key(path) {
            return Ok(true);
        }
        if depth >= MAX_MODULE_DEPTH {
            return Err(RsonDeErrorKind::ExceededRecursionLimit.into());
        }

        let Some(loader) = loading.loader else {
            return Ok(false);
        };
        match loader.load(path)? {
            Some(input) => {
                self.add_module(path.to_vec(), &input, loading, depth + 1)?;
                Ok(true)
            },
            None => Ok(false),
        }
    }

    fn link(
        &mut self,
        current: &[String],
        item: &RsonUse,
        loading: &Loading,
        depth: usize,
    ) -> RsonDeResult<(String, RsonImport)> {
        let first = &item.segments[0];
        let mut target = current.to_vec();
        let mut rest = &item.segments[..];

        if first == "package" || first == "crate" {
            target.clear();
            rest = &rest[1..];
        } else if first == "self" {
            rest = &rest[1..];
        } else {
            while let Some(segment) = rest.first()
                && segment == "super"
            {
                if target.pop().is_none() {
                    return Err(RsonDeError::spanned(
                        RsonDeErrorKind::ModuleNotFound("super".to_string()),
                        segment,
                    ));
                }
                rest = &rest[1..];
            }
        }
        target.extend(rest.iter().map(ident_name));

        let name = match item.name() {
            Some(name) if name != "self" && name != "super" && name != "package" && name != "crate" => ident_name(name),
            _ => return Err(self.module_not_found(&target, first)),
        };
        let node = item.segments.last().unwrap_or(first);

        if item.is_self {
            return if self.ensure_loaded(&target, loading, depth)? {
                Ok((name, RsonImport {
                    module: target,
                    item: None,
                }))
            } else {
                Err(self.module_not_found(&target, node))
            };
        }

        let Some((item_name, parent)) = target.split_last() else {
            return Err(self.module_not_found(&target, node));
        };

        let is_parent_loaded = self.ensure_loaded(parent, loading, depth)?;
        if is_parent_loaded
            && self
                .modules
                .get(parent)
                .is_some_and(|module| module.decls.contains_key(item_name))
        {
            return Ok((name, RsonImport {
                module: parent.to_vec(),
                item: Some(item_name.clone()),
            }));
        }

        if self.ensure_loaded(&target, loading, depth)? {
            Ok((name, RsonImport {
                module: target,
                item: None,
            }))
        } else if is_parent_loaded && !parent.is_empty() {
            let kind = RsonDeErrorKind::ItemNotFound {
                item: item_name.clone(),
                module: parent.join("::"),
            };
            Err(RsonDeError::spanned(kind, node))
        } else if !is_parent_loaded && !parent.is_empty() {
            Err(self.module_not_found(parent, node))
        } else {
            Err(self.module_not_found(&target, node))
        }
    }

    fn module_not_found(&self, path: &[String], node: &Ident) -> RsonDeError {
        let name = if path.is_empty() {
            "package".to_string()
        } else {
            path.join("::")
        };
        RsonDeError::spanned(RsonDeErrorKind::ModuleNotFound(name), node)
    }

    /// The declaration visible under `name` in a module: declared there or imported.
    pub fn find_decl<'a>(&'a self, module: &'a RsonParser, name: &str) -> Option<(&'a RsonParser, &'a RsonDecl)> {
        if let Some(decl) = module.decls.get(name) {
            return Some((module, decl));
        }

        let import = module.imports.get(name)?;
        let target = self.modules.get(&import.module)?;
        let decl = target.decls.get(import.item.as_ref()?)?;
        Some((target, decl))
    }

    /// The declared fields for a struct expression with the given path: `Struct` or `Enum::Variant`.
    pub fn find_fields_decl<'a>(&'a self, module: &'a RsonParser, path: &Path) -> Option<RsonScopedFields<'a>> {
        let mut segments = path.segments.iter();
        let first = ident_name(&segments.next()?.ident);
        let second = segments.next().map(|segment| ident_name(&segment.ident));
        if segments.next().is_some() {
            return None;
        }

        let (module, decl) = self.find_decl(module, &first)?;
        let fields = match (decl, second) {
            (RsonDecl::Struct(decl), None) => &decl.fields,
            (RsonDecl::Enum(decl), Some(variant)) => &decl.variant(&variant)?.fields,
            _ => return None,
        };
        Some(RsonScopedFields { module, fields })
    }

    /// Follows variables, imported modules, field accesses and parentheses to the expression that holds the
    /// value.
    pub fn resolve_expr<'a>(&'a self, mut scoped: RsonScoped<'a>) -> RsonDeResult<RsonScoped<'a>> {
        for _ in 0..MAX_RESOLVE_DEPTH {
            let resolved = match scoped.expr {
                Expr::Field(field) => self.find_field_init_expr(scoped.module, &field.base, &field.member)?,
                Expr::Path(path) => self.find_var_init_expr(scoped, &path.path)?,
                Expr::Paren(paren) => RsonScoped::new(scoped.module, &paren.expr),
                Expr::Group(group) => RsonScoped::new(scoped.module, &group.expr),
                _ => return Ok(scoped),
            };

            if ptr::eq(resolved.expr, scoped.expr) {
                return Ok(scoped);
            }
            scoped = resolved;
        }

        Err(scoped.error(RsonDeError::exceeded_recursion_limit(scoped.expr)))
    }

    /// Finds the expression of `base.member`, where `base` is written in `module`.
    pub fn find_field_init_expr<'a>(
        &'a self,
        module: &'a RsonParser,
        base: &'a Expr,
        member: &Member,
    ) -> RsonDeResult<RsonScoped<'a>> {
        let mut state = FindInitState::default();
        self.find_field_init_expr_inner(RsonScoped::new(module, base), member, &mut state, false)
    }

    fn find_field_init_expr_inner<'a>(
        &'a self,
        base: RsonScoped<'a>,
        member: &Member,
        state: &mut FindInitState,
        nested: bool,
    ) -> RsonDeResult<RsonScoped<'a>> {
        state.enter(base)?;

        let mut base_init = match base.expr {
            Expr::Field(field) => {
                let inner = RsonScoped::new(base.module, &field.base);
                self.find_field_init_expr_inner(inner, &field.member, state, true)?
            },
            Expr::Path(path) => self.find_var_init_expr_inner(base, &path.path, state, nested)?,
            _ => return Err(base.error(RsonDeError::unexpected("variable or field access", base.expr))),
        };

        loop {
            state.enter(base_init)?;

            base_init = match base_init.expr {
                Expr::Field(field) => {
                    let inner = RsonScoped::new(base_init.module, &field.base);
                    self.find_field_init_expr_inner(inner, &field.member, state, true)?
                },
                Expr::Path(path) if path.path.segments.len() > 1 || is_expr_path_none(base_init.expr) => {
                    return Ok(base_init);
                },
                Expr::Path(path) => {
                    let init = self.find_var_init_expr_inner(base_init, &path.path, state, true)?;
                    if ptr::eq(init.expr, base_init.expr) {
                        return Err(base_init.error(match path.path.get_ident() {
                            Some(ident) => RsonDeError::unknown_var(ident),
                            None => RsonDeError::unexpected("variable", base_init.expr),
                        }));
                    }
                    init
                },
                Expr::Paren(paren) => RsonScoped::new(base_init.module, &paren.expr),
                _ => break,
            };
        }

        let field_init = match (base_init.expr, member) {
            (Expr::Struct(struct_expr), Member::Named(name)) => struct_expr
                .fields
                .iter()
                .find(|field| matches!(&field.member, Member::Named(ident) if ident == name))
                .map(|field| &field.expr),
            (Expr::Tuple(tuple), Member::Unnamed(index)) => tuple.elems.get(index.index as usize),
            _ => None,
        };

        match field_init {
            Some(expr) => Ok(RsonScoped::new(base_init.module, expr)),
            None => {
                let kind = RsonDeErrorKind::NoField {
                    field: match member {
                        Member::Named(ident) => ident.to_string(),
                        Member::Unnamed(index) => index.index.to_string(),
                    },
                    base: snippet(base_init.expr),
                };
                Err(base.error(RsonDeError::spanned(kind, member)))
            },
        }
    }

    /// Finds the expression of the variable or imported module named by `path`; returns `source` if there is
    /// none.
    pub fn find_var_init_expr<'a>(&'a self, source: RsonScoped<'a>, path: &Path) -> RsonDeResult<RsonScoped<'a>> {
        let mut state = FindInitState::default();
        self.find_var_init_expr_inner(source, path, &mut state, false)
    }

    fn find_var_init_expr_inner<'a>(
        &'a self,
        source: RsonScoped<'a>,
        path: &Path,
        state: &mut FindInitState,
        nested: bool,
    ) -> RsonDeResult<RsonScoped<'a>> {
        state.enter(source)?;

        let Some(name) = path.get_ident().map(|ident| ident.to_string()) else {
            // Not a var
            return Ok(source);
        };

        let init = if let Some(init) = source.module.vars.get(&name) {
            RsonScoped::new(source.module, init.as_ref())
        } else if let Some(import) = source.module.imports.get(&name)
            && import.item.is_none()
            && let Some(module) = self.modules.get(&import.module)
        {
            let Some(expr) = module.return_expr.as_ref() else {
                let kind = RsonDeErrorKind::NoModuleValue(import.module.join("::"));
                return Err(source.error(RsonDeError::spanned(kind, source.expr)));
            };
            RsonScoped::new(module, expr)
        } else {
            // Not a var
            return Ok(source);
        };

        if !nested {
            let key = (ptr::from_ref(source.module) as usize, name);
            if state.watched_names.contains(&key) {
                return Err(source.error(RsonDeError::spanned(RsonDeErrorKind::RecursiveVar(key.1), source.expr)));
            }
            state.watched_names.insert(key);
        }

        match init.expr {
            Expr::Field(field) => {
                let base = RsonScoped::new(init.module, &field.base);
                self.find_field_init_expr_inner(base, &field.member, state, false)
            },
            Expr::Path(path) => self.find_var_init_expr_inner(init, &path.path, state, false),
            _ => Ok(init),
        }
    }
}

#[derive(Default)]
struct FindInitState {
    watched_names: HashSet<(usize, String)>,
    depth: usize,
}

impl FindInitState {
    fn enter(&mut self, scoped: RsonScoped) -> RsonDeResult<()> {
        self.depth += 1;
        if self.depth > MAX_RESOLVE_DEPTH {
            return Err(scoped.error(RsonDeError::exceeded_recursion_limit(scoped.expr)));
        }
        Ok(())
    }
}
