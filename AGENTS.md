# AGENTS.md

## Project

`rson_rs` (v0.2.1, edition 2024, MIT OR Apache-2.0) is a Serde data format, "Rust Object Notation": a fork of RON whose syntax is
closer to real Rust. The crate is in the middle of a rewrite:

- **New implementation** (`src/de.rs`, `src/ser.rs` and their submodules) parses the input as Rust statements with
  `syn` and deserializes from the resulting AST. On top of plain values it supports `let` variables, field access
  (`user.address.city`), field shorthand (`city`), struct update syntax (`..user`, bare `..` for serde defaults) and
  `map!{ k: v }` for maps.
- **Old implementation** (`src/old/`) is the original hand-written byte parser (RON-like, `{}` for both structs and
  maps, no variables). It is kept only for reference/compatibility and is frozen: do not extend it.

`README.md` and the crate docs in `src/old/mod.rs` still describe the old syntax; `src/lib.rs` has no docs.

## Layout

| Path | Purpose |
| --- | --- |
| `src/lib.rs` | Exposes `de`, `ser`, `old` |
| `src/de.rs` | `from_str`, `RsonDeBuilder` (`deserialize`, `deserialize_var`), `RsonDeserializer` (`serde::Deserializer` over `&syn::Expr`) |
| `src/de/parser.rs` | `RsonParser`: splits statements into `vars` (`let` bindings) and `return_expr` (trailing expression); `resolve_expr` follows variables, field paths and parentheses to a fixpoint; `parse_map_macro` parses `map!{ k: v }` bodies |
| `src/de/accessor.rs` | `SeqAccess` / `MapAccess` / `EnumAccess` implementations |
| `src/de/error.rs` | `RsonDeError`, `Position` (1-based line and column), `snippet` (source text of a node for messages) |
| `src/ser/error.rs` | `RsonSerError` |
| `src/ser/probe.rs` | `is_nested_none`: detects `Some(..Some(None))` so that it is written with explicit `Some(...)` |
| `src/ser.rs` | `to_string_compact`, `to_string_pretty`, `RsonSerBuilder` (`with_vars`, `to_string_var`, `to_writer`), `RsonSerializer` |
| `src/ser/formatter.rs` | `Formatter` trait, `CompactFormatter`, `PrettyFormatter` |
| `src/old/` | Legacy parser, serializer, `Value` and their unit tests |
| `examples/user.rs` | Only example of the new API; `decode`, `decode_file`, `encode`, `transcode` use `rson_rs::old` |
| `tests/roundtrip.rs`, `tests/values.rs`, `tests/errors.rs` | Tests of the new implementation: round-trips of edge-case values, `deserialize_any` users (untagged / internally tagged / flatten), exact error messages and positions |
| `tests/old_roundtrip.rs` | Test of the old implementation |
| `tests/rsons/` | Untracked design sketches of future syntax (`use`, `struct`/`enum` declarations, field defaults, multi-file modules). Not parsed by any code or test yet |

### Serializer variable substitution

`RsonSerBuilder::with_vars` / `add_vars` take `(location, name)` pairs. A location is a path of struct field names,
sequence indices as strings and map keys (compact-serialized, followed by `":"` for the value). When the serializer
reaches that location it writes `name` instead of the value. A location of the form `[.., "..", field, ...]` omits the
listed fields and emits `..name` (or a bare `..` when `name` is empty). The builder's vars are consumed by each
`to_string*` / `to_writer*` call. See `examples/user.rs`.

## Commands

```sh
cargo build --all-targets
cargo test                          # 27 legacy unit tests + integration tests
cargo test --test values --test errors --test roundtrip   # new implementation only
cargo run --example user            # new API demo
cargo +nightly fmt                  # .rustfmt.toml uses unstable options, stable rustfmt ignores them
cargo +nightly fmt --check
cargo clippy --all-targets -- -D warnings   # as in CI; currently fails in examples/, see below
taplo fmt                           # TOML formatting, config in .taplo.toml
```

CI (`.github/workflows/ci.yml`) runs `cargo +nightly fmt --check`, `cargo clippy --all-targets -- -D warnings` and
`cargo test`.

`cargo run --example encode` writes `config.rson` into the working directory; delete it afterwards, do not commit it.

## Conventions

- Formatting: 120 columns, imports grouped `Std` / external / crate with module granularity, trailing comma after
  match block arms. Always format with nightly rustfmt.
- Commit messages: `feat: ...`, `fix: ...`, `refac: ...`, `update: ...` (lowercase, imperative, short).
- Errors: `thiserror` enums plus a `Rson*Result<T>` alias per module. Deserializer errors must carry a `Position` and
  a short message: build them with `RsonDeError::unexpected` / `parse` / `unknown_var` (or `mismatch` in `de.rs`,
  which reports an unresolved identifier as `UnknownVar`), never with `{expr:?}`. Errors raised by serde visitors get
  the position of the nearest enclosing element via `RsonDeError::at`.
- Positions and snippets come from `proc_macro2` spans, which requires its `span-locations` feature.
- Public type names are prefixed with `Rson` (`RsonParser`, `RsonDeserializer`, `RsonSerBuilder`).
- Tests use `serde_derive` macros directly (`serde` is used without the `derive` feature).
- `Cargo.lock` is git-ignored (library crate).

## Format notes

- A document is a sequence of `let name = expr;` statements followed by one trailing expression. Any other statement
  is an `UnsupportedStmt` error.
- Parentheses around a single value are transparent (`(1)` is `1`); a one-element tuple is `(1,)`.
- Fixed-size arrays are serialized as tuples; tuples and arrays are both accepted for them, with a length check.
- Non-finite floats are written as `f64::NAN`, `f64::INFINITY`, `f64::NEG_INFINITY` (`f32::` for `f32`).
- `Some` is implicit by default; `Some(...)` is written only when the inner value is `None` (possibly nested in
  `Some`), which keeps `Option<Option<T>>` lossless.
- `deserialize_any` mapping: struct -> map with string keys, `map!` -> map, array / tuple -> seq, `()` -> unit,
  `Name(x)` -> `x`, `Name(a, b)` -> seq, path -> string of the last segment. Enum variants with data are therefore
  not representable inside untagged / flattened / internally tagged content.
- Borrowed data (`&str`, `&[u8]`) cannot be deserialized: values are always owned.

## Known issues

- `cargo clippy --all-targets -- -D warnings` fails in legacy examples: `unused_io_amount` in `examples/encode.rs`
  and dead fields in `examples/decode.rs`, `examples/decode_file.rs`.
- `span-locations` makes `proc_macro2` keep the text of every parsed input in a thread-local source map for the
  lifetime of the thread, so memory grows with the total size of parsed input.
- `RsonParser` (and `RsonDeBuilder`) is `!Send`, because `syn` AST nodes hold `proc_macro2::Span`.
- `ser.rs` uses `unsafe { String::from_utf8_unchecked }` in `to_string` / `to_string_var`; a custom `Formatter` can
  write invalid UTF-8 through it.
- A struct without a name (`{ a: 1 }`), described in `README.md`, is not supported by the new implementation.
- `syn` is used at 2.x; 3.x is in `Cargo.lock` only as a dependency of the `thiserror` / `serde_derive` proc macros.
