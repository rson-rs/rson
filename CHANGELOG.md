# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Format changes

- Declarations: `struct Name { field: Type = default }` and `enum Name { ... }`. A bare `..` in a value takes
  missing fields from the declared defaults; fields and variants that are not declared are an error. Field
  types are parsed but not checked.
- Modules: `use package::user::{self, User};` imports declared types and the values of other documents.
  Paths start with `package`, `self`, `super` or a child module name.
- **Breaking:** `struct`, `enum` and `use` statements were an `UnsupportedStmt` error and now have a meaning.

### API changes

- `from_file`, `Options::from_file`, `RsonDeBuilder::from_file` read a file as the entry module of a package
  rooted at its directory.
- `RsonLoader` with `FsLoader` and `MemoryLoader`; `RsonDeBuilder::with_loader`, `from_module`, `package`.
- `RsonDeError` has a `module` field, and errors in named modules are displayed as
  `module:line:column: message`.
- New error kinds: `ModuleNotFound`, `ItemNotFound`, `NoModuleValue`, `DuplicateName`, `UndeclaredField`,
  `UndeclaredVariant`.
- **Breaking:** `RsonDeError` has a new public field, so it can no longer be built with a struct literal
  of two fields.
- **Breaking:** name resolution moved from `RsonParser` to the new `RsonPackage` (`resolve_expr`,
  `find_field_init_expr`, `find_var_init_expr` now work on `RsonScoped`, an expression with its module).
  `RsonParser::new` is private; `RsonDeserializer::new` and `new_with_expr` take a package;
  `resolve_expr` / `resolve_current_expr` are replaced by `resolve`; the accessors take `RsonScoped` fields.

## [0.3.0] - 2026-12-19

The crate has been rewritten. Documents are now parsed as Rust code with `syn`, and both the format and the
API are incompatible with 0.2.

### Format changes

- **Breaking:** struct names are required: `Point { x: 1, y: 2 }` instead of `{ x: 1, y: 2 }`; newtype and
  tuple structs need their name as well.
- **Breaking:** maps are written as `map! { key: value }` instead of `{ key: value }`.
- **Breaking:** an enum variant is written with its enum name, `Enum::Variant`. The short form is still
  read where the type is known.
- **Breaking:** bytes are written as byte strings (`b"..."`).
- **Breaking:** a tuple of one element is `(1,)`; `(1)` is a parenthesized value.
- Variables: `let name = value;` statements, use by name, field and tuple index access (`user.address.city`,
  `pair.0`), field shorthand, struct update syntax (`..base`) and a bare `..` for the defaults of the Rust
  type.
- `Some` is optional when reading and is not written, except around `None` in nested options.
- Ranges: `1..5`, `1..=5`, `1..`, `..5`, `..=5`.
- Non-finite floats: `f64::NAN`, `f64::INFINITY`, `f64::NEG_INFINITY`.
- Number type suffixes (`5u8`, `1.5f32`) are checked against the target type; `b'a'` is a `u8`.
- Raw identifiers: `r#type` for names that are Rust keywords, `r#None` and `r#Some` for names that would
  otherwise mean an `Option`.
- Enum variants inside untagged, internally tagged, adjacently tagged and flattened types.

### API changes

- **Breaking:** new entry points: `from_str`, `from_bytes`, `from_reader`, `from_str_seed`,
  `to_string_compact`, `to_string_pretty`, `to_writer_compact`, `to_writer_pretty`. The contents of the
  `de` and `ser` modules are new; the `value` module and the `Value` type are gone.
- **Breaking:** new error types. `RsonDeError` has a `kind` (`RsonDeErrorKind`) and a `span` with the start
  and end position in the document; `RsonSerError` is a separate type.
- `de::builder()` parses a document once and deserializes its value and its variables separately.
- `ser::compact()`, `ser::pretty()` and `ser::builder(formatter)` configure serialization; values can be
  replaced with variable names (`with_vars`) and preceded by comments (`with_comments`).
- `PrettyFormatter` options: indentation, trailing comma, explicit `Some`, short variant names, compact
  arrays, tuples, structs and maps, depth limit. Custom output through the `Formatter` trait.
- `Options` with a recursion limit (128 by default) for both directions. Deeply nested input and long
  operator chains are an error instead of a stack overflow.
- Names that are not valid identifiers are rejected by the serializer instead of producing output that
  cannot be read back.

### Miscellaneous

- The minimum supported Rust version is 1.88; the crate uses the 2024 edition.
- The license in the manifest is now `MIT OR Apache-2.0` (it was `MIT`).
- Format specification in `docs/grammar.md`.
