## Rust Object Notation

[![Build Status](https://github.com/rson-rs/rson/actions/workflows/ci.yml/badge.svg)](https://github.com/rson-rs/rson/actions/workflows/ci.yml)
[![Crates.io](https://img.shields.io/crates/v/rson_rs.svg)](https://crates.io/crates/rson_rs)
[![Docs](https://docs.rs/rson_rs/badge.svg)](https://docs.rs/rson_rs)
[![Gitter](https://badges.gitter.im/rson-rs/rson.svg)](https://gitter.im/rson-rs/rson)

RSON is a readable data serialization format whose syntax is a subset of Rust expression syntax: a value
is written the way it would be written in Rust source code. It supports all of
[Serde's data model](https://serde.rs/data-model.html) and adds variables, so that repeated parts of a
document can be named and reused.

RSON started as a fork of [RON](https://github.com/ron-rs/ron). The difference is the syntax: RON writes
structs as `Name(field: value)`, RSON writes them as Rust does, `Name { field: value }`.

### Example

```rust,ignore
// Line and /* block */ comments are allowed.
let plastic = "plastic";

Scene {
    materials: map! {
        "metal": Material { reflectivity: 1.0 },
        plastic: Material { reflectivity: 0.5 },
    },
    entities: [
        Entity { name: "hero", material: "metal", position: (0.0, 1.5) },
        Entity { name: "monster", material: plastic, position: (4.0, -2.0) },
    ],
    light: Light::Point { intensity: 0.8, color: Color::Rgb(255, 240, 200) },
    fog: None,
}
```

### Usage

```sh
cargo add rson_rs
```

```rust
use rson_rs::{from_str, to_string_compact, to_string_pretty};
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Player {
    name: String,
    level: u32,
    position: (f32, f32),
    guild: Option<String>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let player: Player = from_str(
        r#"
        Player {
            name: "Ferris",
            level: 7,
            position: (1.5, -2.0),
            guild: "Rustaceans", // `Some(...)` is optional
        }
        "#,
    )?;
    assert_eq!(player.guild.as_deref(), Some("Rustaceans"));

    assert_eq!(
        to_string_compact(&player)?,
        r#"Player{name:"Ferris",level:7,position:(1.5,-2.0),guild:"Rustaceans"}"#
    );
    assert_eq!(
        to_string_pretty(&player)?,
        r#"Player {
    name: "Ferris",
    level: 7,
    position: (
        1.5,
        -2.0,
    ),
    guild: "Rustaceans",
}"#
    );
    Ok(())
}
```

Other entry points: `from_file`, `from_bytes`, `from_reader`, `from_str_seed`, `to_writer_compact`, `to_writer_pretty`,
and the builders `de::builder()`, `ser::compact()`, `ser::pretty()` described below.

### Syntax

A document is a sequence of `let` statements followed by one expression, the value of the document.
The full description is in [docs/grammar.md](https://github.com/rson-rs/rson/blob/master/docs/grammar.md).

| Data type           | RSON                                                                   |
| ------------------- | ---------------------------------------------------------------------- |
| `bool`              | `true`, `false`                                                        |
| integers            | `42`, `-1`, `0xff`, `0b101`, `1_000`, `5u8`, `b'a'`                    |
| floats              | `1.5`, `-2`, `1e3`, `f64::NAN`, `f64::INFINITY`, `f64::NEG_INFINITY`   |
| `char`              | `'c'`, `'\n'`                                                          |
| strings             | `"text"`, `"escaped \"quotes\""`, `r#"raw "string""#`                  |
| bytes               | `b"bytes"`                                                             |
| `Option`            | `None`, `Some(1)` or just `1`                                          |
| unit                | `()`                                                                   |
| unit struct         | `Name`                                                                 |
| newtype struct      | `Name(1)`                                                              |
| tuple struct        | `Name(1, "a")`                                                         |
| struct              | `Name { a: 1, b: "text" }`                                             |
| tuple               | `(1, "a")`, `(1,)`                                                     |
| sequence            | `[1, 2, 3]`                                                            |
| fixed-size array    | `(1, 2, 3)` or `[1, 2, 3]`                                             |
| map                 | `map! { "key": 1, "other": 2 }`                                        |
| enum variants       | `Enum::Unit`, `Enum::Newtype(1)`, `Enum::Tuple(1, 2)`, `Enum::Struct { a: 1 }` |
| ranges              | `1..5`, `1..=5`, `1..`, `..5`                                          |

Struct names are required and checked. The enum name of a variant is optional when the target type is
known (`Unit`, `Newtype(1)`). Trailing commas are allowed everywhere. Parentheses around a single value
only group it: `(1)` is `1`, a tuple of one element is `(1,)`.

Names that are Rust keywords are written as raw identifiers, for example a field renamed to `type` is
`r#type: 1`. A unit variant or unit struct named `None` is `r#None`, to tell it from the empty `Option`.

#### Variables

```rust
use rson_rs::de;
use serde::Deserialize;

#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Server {
    host: String,
    port: u16,
    tls: bool,
    tags: Vec<String>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let document = de::builder().from_str(
        r#"
        let host = "example.org";
        let base = Server { host, port: 80, tags: ["web"], .. };
        let ports = (443, 8443);

        [
            base,
            Server { port: ports.0, tls: true, ..base },
            Server { host: "backup.example.org", port: base.port, .. },
        ]
        "#,
    )?;

    let servers: Vec<Server> = document.deserialize()?;
    assert_eq!(servers[1].host, "example.org");
    assert_eq!(servers[1].port, 443);
    assert_eq!(servers[1].tags, ["web"]);
    assert_eq!(servers[2].tags, Vec::<String>::new());

    // Variables can be read on their own.
    let ports: (u16, u16) = document.deserialize_var("ports")?;
    assert_eq!(ports, (443, 8443));
    Ok(())
}
```

- `let name = value;` defines a variable. A name can be defined only once; the order of definitions does
  not matter.
- A variable is used by name, and its parts by field or tuple index: `base.port`, `ports.0`.
- `Server { host, .. }` is the field shorthand for `host: host`.
- `..base` takes the fields that are not listed from another struct value.
- A bare `..` leaves the remaining fields to the defaults of the Rust type (`#[serde(default)]`).

#### Declarations and modules

A document can declare the structs and enums it uses. A declaration gives default values to fields and lets
the parser reject misspelled field and variant names. Declarations and whole documents can be shared between
files with `use`.

```rust
use rson_rs::de::{self, loader::MemoryLoader};
use serde::Deserialize;

#[derive(Debug, PartialEq, Deserialize)]
struct Server {
    host: String,
    port: u16,
    tls: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let loader = MemoryLoader::new()
        .with_module(
            "server",
            r#"
            struct Server {
                host: String,
                port: u16 = 443,
                tls: bool = true,
            }

            // The value of this module.
            Server { host: "example.org", .. }
            "#,
        )
        .with_module(
            "main",
            r#"
            use package::server::{self, Server};

            [
                server,
                Server { host: "backup.example.org", port: 8443, .. },
                Server { tls: false, ..server },
            ]
            "#,
        );

    let servers: Vec<Server> = de::builder().with_loader(loader).from_module("main")?.deserialize()?;
    assert_eq!(servers[0], Server { host: "example.org".into(), port: 443, tls: true });
    assert_eq!(servers[1], Server { host: "backup.example.org".into(), port: 8443, tls: true });
    assert_eq!(servers[2], Server { host: "example.org".into(), port: 443, tls: false });
    Ok(())
}
```

- `struct Name { field: Type = default, ... }` and `enum Name { ... }` declare a type. Field types are
  written as Rust types but are not checked yet.
- A bare `..` in a value takes the missing fields from the defaults of the declaration; without `..` a
  missing field is left to the Rust type, as before.
- A value of a declared struct or enum may only use the declared fields and variants.
- A module is a document. With files, `rson_rs::from_file("config/main.rson")` reads the module `main` of the
  package in `config/`; `user::address` is `config/user/address.rson`. Other sources implement `RsonLoader`.
- `use` paths start with `package` (the root), `self`, `super`, or the name of a child module.
- `use` imports declared types, and modules themselves (`use package::server;` or `server::{self}`). An
  imported module stands for its value, the trailing expression of its document. Variables are private to
  their document.
- Errors in a named module are reported with its path: `server:5:17: Expected u16, found "http"`.

#### Comments

`// line` and `/* block */` comments (block comments can be nested) are allowed anywhere between tokens.
Doc comments (`///`, `/** */`) are accepted and ignored as well.

### Serialization

`to_string_compact` writes without whitespace, `to_string_pretty` with one item per line. The pretty output
is configured with `PrettyFormatter`:

```rust
use rson_rs::ser::{self, formatter::PrettyFormatter};
use serde::Serialize;

#[derive(Serialize)]
struct Report {
    title: String,
    scores: Vec<u8>,
    range: std::ops::Range<u8>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let report = Report {
        title: "Weekly".to_string(),
        scores: vec![98, 87, 92],
        range: 0..100,
    };

    let formatter = PrettyFormatter::new().with_compact_arrays(true);
    assert_eq!(
        ser::builder(formatter).to_string(&report)?,
        r#"Report {
    title: "Weekly",
    scores: [98, 87, 92],
    range: 0..100,
}"#
    );
    Ok(())
}
```

Available options: `with_indent`, `with_use_trailing_comma`, `with_explicit_some`,
`with_full_enum_variant_name`, `with_compact_arrays`, `with_compact_tuples`, `with_compact_structs`,
`with_compact_maps`, `with_depth_limit`.

#### Writing variables and comments

The serializer can replace a value with a variable name and put a comment before a value. Both are addressed
by the path to the value: field names, element indices and map keys.

```rust
use rson_rs::ser;
use serde::Serialize;

#[derive(Serialize)]
struct Address {
    city: String,
    zip: u32,
}

#[derive(Serialize)]
struct User {
    name: String,
    address: Address,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let user = User {
        name: "Alice".to_string(),
        address: Address {
            city: "Rustville".to_string(),
            zip: 10001,
        },
    };

    let mut serializer = ser::pretty();
    let city = serializer.to_string_var(&user.address.city, "city")?;
    let document = serializer
        .with_vars([(["address", "city"], "city")])
        .with_comments([(["name"], "Display name")])
        .to_string(&user)?;

    assert_eq!(
        format!("{city}\n{document}"),
        r#"let city = "Rustville";
User {
    // Display name
    name: "Alice",
    address: Address {
        city,
        zip: 10001,
    },
}"#
    );
    Ok(())
}
```

### Errors

Deserialization errors carry the position in the document and a short message:

```rust
use rson_rs::{Position, RsonDeErrorKind, from_str};

let err = from_str::<Vec<u8>>("[1, 2,\n \"three\"]").unwrap_err();
assert_eq!(err.to_string(), "2:2: Expected u8, found `\"three\"`");
assert_eq!(err.position(), Some(Position { line: 2, column: 2 }));

let err = from_str::<u8>("let a = 1;\nb").unwrap_err();
assert_eq!(err.kind, RsonDeErrorKind::UnknownVar("b".to_string()));
```

### Limits

Nesting is limited to 128 levels by default, for both reading and writing; deeper data is an error
instead of a stack overflow. The limit is changed with `Options`:

```rust
use rson_rs::Options;

let options = Options::new().with_recursion_limit(4);
assert!(options.from_str::<Vec<Vec<u8>>>("[[1], [2]]").is_ok());
assert!(options.from_str::<Vec<Vec<Vec<Vec<Vec<u8>>>>>>("[[[[[1]]]]]").is_err());
```

### Limitations

- RSON is not fully self-describing. `#[serde(untagged)]`, `#[serde(tag = "...")]` and `#[serde(flatten)]`
  work, with two restrictions inside such types: an enum variant must be written with its enum name
  (`Enum::Variant(1)`, which is what the serializer does), and a newtype struct cannot be told from its
  content (`Wrapper(1)` and `1` are the same).
- Struct, enum, variant and field names must be valid Rust identifiers. Names produced by
  `#[serde(rename = "...")]` that are not identifiers are rejected by the serializer.
- Values are always deserialized as owned data: `&str` and `&[u8]` fields are not supported.
- The parser is built on [`syn`](https://docs.rs/syn). A parsed document is not `Send`, and the text of
  every parsed document stays in memory until its thread exits, which matters for long-running threads
  that parse a lot of input.

### Why not RON?

RON is the closest relative, and a good choice if you do not need variables. RSON differs in two ways:

- structs use braces, as in Rust, so a document can be read and highlighted as Rust code;
- values can be named with `let` and reused, including parts of other values and struct update syntax.

The price is that maps need the `map!` prefix, because `{ ... }` alone is a block in Rust.

## License

Licensed under either of

- Apache License, Version 2.0, ([LICENSE-APACHE](https://github.com/rson-rs/rson/blob/master/LICENSE-APACHE)
  or [apache.org/licenses/LICENSE-2.0](https://www.apache.org/licenses/LICENSE-2.0))
- MIT license ([LICENSE-MIT](https://github.com/rson-rs/rson/blob/master/LICENSE-MIT) or [opensource.org/licenses/MIT](https://opensource.org/licenses/MIT))

at your option.
