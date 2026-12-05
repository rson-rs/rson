# AGENTS.md

## Project

`rson_rs` (v0.2.1, edition 2021, MIT) is a Serde data format, "Rust Object Notation": a fork of RON whose syntax is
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
| `src/de/parser.rs` | `RsonParser`: splits statements into `vars` (`let` bindings) and `return_expr` (trailing expression); resolves variables and field paths; `map!` token rewriting |
| `src/de/accessor.rs` | `SeqAccess` / `MapAccess` / `EnumAccess` implementations |
| `src/de/error.rs`, `src/ser/error.rs` | `RsonDeError`, `RsonSerError` (`thiserror`) |
| `src/ser.rs` | `to_string_compact`, `to_string_pretty`, `RsonSerBuilder` (`with_vars`, `to_string_var`, `to_writer`), `RsonSerializer` |
| `src/ser/formatter.rs` | `Formatter` trait, `CompactFormatter`, `PrettyFormatter` |
| `src/old/` | Legacy parser, serializer, `Value` and their unit tests |
| `examples/user.rs` | Only example of the new API; `decode`, `decode_file`, `encode`, `transcode` use `rson_rs::old` |
| `tests/roundtrip.rs` | Only test of the new implementation; `tests/old_roundtrip.rs` covers the old one |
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
cargo test                          # 27 legacy unit tests + 2 roundtrip tests
cargo test --test roundtrip         # new implementation only
cargo run --example user            # new API demo
cargo +nightly fmt                  # .rustfmt.toml uses unstable options, stable rustfmt ignores them
cargo +nightly fmt --check
cargo clippy --all-targets          # currently FAILS, see below
taplo fmt                           # TOML formatting, config in .taplo.toml
```

There is no working CI: `.travis.yml` and `bors.toml` are leftovers from 2017.

`cargo run --example encode` writes `config.rson` into the working directory; delete it afterwards, do not commit it.

## Conventions

- Formatting: 120 columns, imports grouped `Std` / external / crate with module granularity, trailing comma after
  match block arms. Always format with nightly rustfmt.
- Commit messages: `feat: ...`, `fix: ...`, `refac: ...`, `update: ...` (lowercase, imperative, short).
- Errors: `thiserror` enums plus a `Rson*Result<T>` alias per module; convert with `?` and `#[from]`.
- Public type names are prefixed with `Rson` (`RsonParser`, `RsonDeserializer`, `RsonSerBuilder`).
- Tests use `serde_derive` macros directly (`serde` is used without the `derive` feature).
- `Cargo.lock` is git-ignored (library crate).

## Known issues

Verified against the current code; fix these rather than working around them.

- `cargo clippy` fails on two deny-by-default lints, both in legacy code: infinite recursion in `Display` for
  `old::de::Error::Parser` (`src/old/de/error.rs:60`) and `Ord` implemented next to derived `PartialOrd`
  (`src/old/value.rs:37`). About 50 further warnings, most of them in `src/old/`.
- Panics on reachable input: `deserialize_any` (`src/de.rs:202`) and `deserialize_bytes` (`src/de.rs:318`) are
  `todo!()`. This breaks `#[serde(untagged)]`, `#[serde(flatten)]`, internally tagged enums, `serde_json::Value`
  and `&[u8]`.
- A top-level `map!{...}` cannot be deserialized (`NoStatements`): `syn` parses a trailing brace macro as
  `Stmt::Macro`, which `RsonParser::new` ignores. Nested maps work.
- One-element tuples do not round-trip: serialized as `(1)`, which `syn` parses as `Expr::Paren`.
- Non-finite floats are serialized with `ryu::Buffer::format_finite`, producing garbage numbers for `NaN` / `inf`.
- Integer literals are rejected for float targets (`de::from_str::<f64>("1")` fails).
- `i8::MIN`-style values fail (`-128`): the literal is parsed as positive before negation.
- `Option<Option<T>>`: `Some(None)` is serialized as `None` (compact formatter never writes `Some(...)`).
- No length checks: `(1, 2, 3)` deserializes into `(u8, u8)`; any path deserializes into `()`.
- Unknown identifiers produce a type error with a full `syn` AST dump instead of "variable not found"; error messages
  in general embed `{expr:?}` and carry no line/column.
- Unsupported statements (`use`, items, `let` with non-identifier patterns) are silently dropped by the parser.
- `ser.rs` uses `unsafe { String::from_utf8_unchecked }` in `to_string` / `to_string_var`.
- `README.md` says "dual-licensed under Apache-2.0 and MIT", while `Cargo.toml` and `LICENSE` are MIT only.
