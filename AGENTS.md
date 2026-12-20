# AGENTS.md

## Project

`rson_rs` (v0.3.0, edition 2024, MSRV 1.88, MIT OR Apache-2.0) is a Serde data format, "Rust Object Notation": a fork of RON whose syntax is
closer to real Rust.

The input is parsed as Rust statements with `syn` and deserialized from the resulting AST. On top of plain values it
supports `let` variables, field access (`user.address.city`), field shorthand (`city`), struct update syntax
(`..user`, bare `..` for serde defaults) and `map!{ k: v }` for maps. The original hand-written RON-like parser
(`src/old/`) has been removed; it is available in git history only.

## Layout

| Path | Purpose |
| --- | --- |
| `README.md` | User documentation; included as the crate docs, so its `rust` code blocks are doctests. RSON samples are marked `rust,ignore` and checked by `tests/docs.rs` |
| `docs/grammar.md` | Format specification: grammar, accepted values per type, serialization rules, `deserialize_any` mapping |
| `src/lib.rs` | Crate docs (`README.md`), crate lints (`deny(unsafe_code)`, no `unwrap` / `expect` / `panic` outside tests); modules `de`, `ser`, `options`; re-exports of the entry points, `Options` and the error types |
| `src/options.rs` | `Options { recursion_limit }` with `from_str` / `from_bytes` / `from_reader` / `from_str_seed` / `to_string_*` / `to_writer_*`; `with_stack` runs a closure on a stack large enough for the recursion limit (`stacker`) |
| `src/de.rs` | `from_str`, `from_bytes`, `from_reader`, `from_str_seed`, `RsonDeBuilder` (`with_options`, `deserialize`, `deserialize_seed`, `deserialize_var`), `RsonDeserializer` (`serde::Deserializer` over `&syn::Expr`) |
| `src/de/parser.rs` | `RsonParser`, one parsed document (module): lexes the input, checks nesting (`check_nesting`), parses statements with its own loop over `syn` parsers (`parse_statements`) into `vars`, `return_expr`, `decls`, `uses`; `imports` is filled by `RsonPackage`; `parse_map_macro` parses `map!{ k: v }` bodies; `ident_name` / `ident_is` strip `r#` |
| `src/de/package.rs` | `RsonPackage`: the entry document and the modules it imports; loading and linking of `use` statements; `resolve_expr` and the `find_*` functions follow variables, imported modules and field paths across modules on `RsonScoped` (expression + module); `find_decl` / `find_fields_decl` look declarations up |
| `src/de/decl.rs` | `RsonDecl` and friends: parsing of `struct` / `enum` declarations (`field: Type = default`), which `syn` cannot parse itself |
| `src/de/loader.rs` | `RsonLoader` trait, `FsLoader` (`a::b` is `<root>/a/b.rson`), `MemoryLoader` |
| `src/de/accessor.rs` | `SeqAccess` / `MapAccess` / `EnumAccess` implementations; `RsonVariantMapAccessor` presents `Enum::Variant(..)` as a single-entry map for `deserialize_any` |
| `src/de/error.rs` | `RsonDeError { kind, span }`, `RsonDeErrorKind`, `Span`, `Position` (1-based line and column, `end` is exclusive), `snippet` (source text of a node for messages) |
| `src/ser.rs` | `to_string_*`, `to_writer_*`, `RsonSerBuilder` (`with_options`, `with_vars`, `with_comments`, `to_string_var`, `to_writer`), `RsonSerializer`, `identifier` (validation and `r#`), range output |
| `src/ser/formatter.rs` | `Formatter` trait, `CompactFormatter`, `PrettyFormatter` (indent, trailing comma, explicit `Some`, short variant names, compact arrays / tuples / structs / maps, depth limit) |
| `src/ser/error.rs` | `RsonSerError` |
| `src/ser/probe.rs` | `is_nested_none`: detects `Some(..Some(None))` so that it is written with explicit `Some(...)` |
| `examples/` | `user` (variables on both sides), `decode`, `decode_file` (reads `examples/example.rson`), `encode` (pretty output to stdout), `transcode` (RSON to JSON through `serde_json::Value`) |
| `tests/de.rs`, `tests/ser.rs` | Accepted syntax per data type and exact compact / pretty output |
| `tests/format.rs` | Byte strings, byte literals, number suffixes, ranges, `PrettyFormatter` options, comments |
| `tests/vars.rs` | Variables, field access, struct update, `deserialize_var`, serializer variable substitution, `tests/rsons/simple/user.rson` |
| `tests/roundtrip.rs`, `tests/values.rs` | Round-trips of edge-case values, `deserialize_any` users (untagged / internally tagged / flatten) |
| `tests/modules.rs` | Declarations (defaults, undeclared names), `use`, loaders, errors in modules, the package in `tests/rsons/complex` |
| `tests/robustness.rs` | Recursion limits, identifier validation and raw identifiers, enums inside untagged / tagged / flattened types |
| `tests/docs.rs` | Parses every `rust,ignore` block of `README.md` as a document |
| `tests/errors.rs`, `tests/api.rs` | Exact error messages, kinds and spans; entry points, `Options`, seeds |
| `tests/rsons/` | `simple/user.rson` is read by `tests/vars.rs`; `complex/` is a package of three modules read by `tests/modules.rs` |

### Serializer locations: variables and comments

`RsonSerBuilder::with_vars` / `add_vars` take `(location, name)` pairs. A location is a path of struct field names
(`"start"` / `"end"` for range bounds), sequence indices as strings (also for tuple fields; the value inside a newtype
struct or variant is index `"0"`) and map keys (compact-serialized, followed by `":"` for the value). When the
serializer reaches that location it writes `name` instead of the value. A location of the form
`[.., "..", field, ...]` omits the listed fields and emits `..name` (or a bare `..` when `name` is empty).

`with_comments` / `add_comments` take `(location, text)` pairs with the same locations (an empty location is the
document itself). The comment is written before the struct field, sequence element or map key: as `// ` lines by
`PrettyFormatter`, as `/* */` by `CompactFormatter` and inside compact containers.

Vars and comments are consumed by each `to_string*` / `to_writer*` call. See `examples/user.rs`.

### Recursion limit

`Options::recursion_limit` (default 128) bounds three things: the estimated AST depth of the input, checked on tokens
before `syn` runs (`check_nesting` counts nested groups plus operators and keywords between separators, so long
operator chains are rejected too); the depth of deserialization, including through variables; the depth of
serialization. `syn` needs about 20 KB of stack per nesting level in debug builds, so parsing, deserialization and
`RsonSerBuilder` serialization run under `Options::with_stack`, which switches to a larger stack when the current one
is too small. Without a limit there is no such protection. A `RsonSerializer` used directly checks the limit but does
not grow the stack.

## Commands

```sh
cargo build --all-targets
cargo test                          # integration tests in tests/ and doctests (README.md, rustdoc examples)
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
cargo run --example user
cargo +nightly fmt                  # .rustfmt.toml uses unstable options, stable rustfmt ignores them
cargo +nightly fmt --check
cargo clippy --all-targets -- -D warnings   # as in CI
taplo fmt                           # TOML formatting, config in .taplo.toml
```

CI (`.github/workflows/ci.yml`) runs `cargo +nightly fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test` in debug and release, `cargo doc` with `-D warnings`, and `cargo check --all-targets` on the MSRV.

Before a release: move the entries of `[Unreleased]` in `CHANGELOG.md` under the new version with its date, bump
`version` in `Cargo.toml`, run `cargo publish --dry-run`. Links in `README.md` must be absolute (it is rendered on
crates.io and docs.rs).

## Conventions

- Formatting: 120 columns, imports grouped `Std` / external / crate with module granularity, trailing comma after
  match block arms. Always format with nightly rustfmt.
- Commit messages: `feat: ...`, `fix: ...`, `refac: ...`, `update: ...` (lowercase, imperative, short).
- Errors: `Clone + PartialEq`, `#[non_exhaustive]` kinds, a `Rson*Result<T>` alias per module. Deserializer errors
  must carry a span and a short message: build them with `RsonDeError::spanned` / `unexpected` / `unknown_var` (or
  `mismatch` in `de.rs`, which reports an unresolved identifier as `UnknownVar`), never with `{expr:?}`. Errors raised
  by serde visitors get the span of the nearest enclosing element via `RsonDeError::at`, and the struct / enum name
  via `with_outer`.
- Names read from the input are compared through `ident_is` / `ident_name` (they strip `r#`), except `None` and
  `Some`, which must stay raw-sensitive (`is_expr_path_none`, `some_call_arg`).
- An expression is meaningful only together with its module: pass `RsonScoped`, create nested deserializers with
  `child` (same module) or `child_scoped`, and never resolve an expression against another module's variables.
  The trait methods of `RsonDeserializer` start with `self.resolve()?` and run their body in `this.labeled(..)`,
  which stamps errors with the module of the resolved expression (`RsonDeError::in_module`); errors created
  outside of it must be stamped where they are created.
- Declared field types are parsed (`syn::Type`) and kept in `RsonFieldDecl::ty` for a future type check; nothing
  reads them yet.
- Every recursion into a nested value goes through `RsonDeserializer::child` (deserializer) or `enter` / `leave`
  (serializer) so that the recursion limit holds.
- Positions and snippets come from `proc_macro2` spans, which requires its `span-locations` feature.
- Public type names are prefixed with `Rson` (`RsonParser`, `RsonDeserializer`, `RsonSerBuilder`).
- Tests use `serde_derive` macros directly; doctests use `serde::{Deserialize, Serialize}` (the `derive` feature is
  enabled for dev-dependencies only).
- Public items have rustdoc comments. A change of syntax or behaviour must be reflected in `README.md` and
  `docs/grammar.md`; statements there are backed by tests, so add one when documenting new behaviour.
- `Cargo.lock` is git-ignored (library crate).
- User-visible changes go into `CHANGELOG.md`, with format changes and API changes in separate sections.
- `rust-version` in `Cargo.toml` is the MSRV; clippy's `incompatible_msrv` lint checks std APIs against it. Raising
  it needs a changelog entry and the new version in the `msrv` CI job.
- `syn` and `proc-macro2` are used without default features: `syn` has no `extra-traits`, so AST nodes have no
  `Debug` / `PartialEq` (compare with `match`, print with `snippet`).

## Format notes

- A document is a sequence of `let`, `use`, `struct` and `enum` statements followed by one trailing expression. Any
  other statement is an `UnsupportedStmt` error.
- Declarations give defaults (used only with a bare `..`) and restrict field and variant names; `use` imports
  declared types and module values, never variables. See `docs/grammar.md`.
- Variables form one flat namespace: defining a name twice is a `DuplicateVar` error, and a variable may be used
  before its `let` (forward reference).
- Parentheses around a single value are transparent (`(1)` is `1`); a one-element tuple is `(1,)`.
- Fixed-size arrays are serialized as tuples; tuples and arrays are both accepted for them, with a length check.
- Non-finite floats are written as `f64::NAN`, `f64::INFINITY`, `f64::NEG_INFINITY` (`f32::` for `f32`).
- Number suffixes must match the target type (`5u8` is not an `i32`; `usize` / `isize` match `u64` / `i64`); `b'a'`
  is a `u8`. `deserialize_any` ignores suffixes.
- Bytes (`serialize_bytes`) are written as `b"..."`; a plain `Vec<u8>` is still an array.
- `Range`, `RangeInclusive`, `RangeFrom`, `RangeTo`, `RangeToInclusive` are written as `a..b`, `a..=b`, `a..`, `..b`,
  `..=b` (a range used as a bound is parenthesized) and read from either that or the struct form. A user struct with
  one of these names is written as a range only if its first field is `start` (`end` for `RangeTo*`).
- `Some` is implicit by default; `Some(...)` is written only when the inner value is `None` (possibly nested in
  `Some`), which keeps `Option<Option<T>>` lossless.
- Enum variants are always written with the enum name (`Enum::Variant`), except by
  `PrettyFormatter::with_full_enum_variant_name(false)`. On input the enum name is optional for typed targets.
- Identifiers that are Rust keywords, `None` or `Some` are written as raw identifiers (`r#type`, `r#None`); names
  that are not identifiers, and `self` / `Self` / `super` / `crate` / `_`, are an `InvalidIdentifier` error. On input
  `r#name` and `name` are the same name, but `r#None` / `r#Some(..)` are never an `Option`.
- `deserialize_any` mapping: struct -> map with string keys, `map!` -> map, array / tuple -> seq, `()` -> unit,
  range -> map of its bounds, `Name(x)` -> `x`, `Name(a, b)` -> seq, single-segment path -> string. A path with an
  enum name is an enum variant: `E::V` -> string `"V"`, `E::V(..)` / `E::V { .. }` -> single-entry map
  `{"V": content}`, which is what serde expects for enums inside untagged / tagged / flattened types. A variant
  written without its enum name is read as a struct there, and newtype structs are transparent, so an untagged enum
  cannot tell `Wrapper(1)` from `1`.
- Borrowed data (`&str`, `&[u8]`) cannot be deserialized: values are always owned.

## Known issues

- `span-locations` makes `proc_macro2` keep the text of every parsed input in a thread-local source map for the
  lifetime of the thread, so memory grows with the total size of parsed input.
- `RsonParser` (and `RsonDeBuilder`) is `!Send`, because `syn` AST nodes hold `proc_macro2::Span`.
- Stack growth relies on `stacker`, which is a no-op on targets it does not support (for example wasm); there a small
  stack can still overflow below the recursion limit.
- `syn` is used at 2.x; 3.x is in `Cargo.lock` only as a dependency of the `thiserror` / `serde_derive` proc macros.
