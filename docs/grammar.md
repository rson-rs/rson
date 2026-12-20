# RSON grammar

RSON documents are parsed as Rust code, so the lexical rules (comments, whitespace, identifiers, literals)
are those of Rust. Only a small part of the expression grammar is accepted; this document describes that
part and how it maps to [Serde's data model](https://serde.rs/data-model.html).

RSON is read against a Rust type: the same text can be valid for one type and invalid for another. The
rules for types that describe themselves (`serde_json::Value`, untagged enums and similar) are listed
[at the end](#self-describing-types).

## Document

```ebnf
document   = { statement }, [ value ] ;
statement  = let | use | struct | enum ;
let        = "let", IDENT, "=", value, ";" ;
```

The trailing value is the value of the document. A document without it can only be read variable by
variable (`RsonDeBuilder::deserialize_var`), or used for its declarations. Any other Rust statement or item
(`fn`, `mod`, `const`, `let` with a pattern or a type, an expression followed by `;`) is an error.

`use`, `struct` and `enum` statements are described under [Declarations](#declarations) and
[Modules](#modules).

## Values

```ebnf
value      = literal | negative | path | call | struct | tuple | array | map | range | field | group ;

negative   = "-", ( INTEGER | FLOAT ) ;
path       = IDENT, { "::", IDENT } ;
call       = path, "(", [ values ], ")" ;
struct     = path, "{", [ fields ], [ rest ], "}" ;
fields     = field_init, { ",", field_init }, [ "," ] ;
field_init = IDENT, [ ":", value ] ;
rest       = "..", [ value ] ;
tuple      = "(", ")" | "(", value, ",", [ values ], ")" ;
array      = "[", [ values ], "]" ;
map        = "map", "!", "{", [ entry, { ",", entry }, [ "," ] ], "}" ;
entry      = value, ":", value ;
range      = [ value ], ( ".." | "..=" ), [ value ] ;
field      = value, ".", ( IDENT | INTEGER ) ;
group      = "(", value, ")" ;

values     = value, { ",", value }, [ "," ] ;
literal    = "true" | "false" | INTEGER | FLOAT | CHAR | STRING | BYTE | BYTE_STRING ;
```

`IDENT` is a Rust identifier, possibly raw (`r#type`). `INTEGER`, `FLOAT`, `CHAR`, `STRING`, `BYTE` and
`BYTE_STRING` are Rust literals, including raw strings (`r#"..."#`, `br#"..."#`), digit separators (`1_000`),
radix prefixes (`0x`, `0o`, `0b`) and type suffixes (`5u8`, `1.5f32`).

Anything else that Rust would parse as an expression (operators, blocks, closures, method calls, references,
casts, other macros) is rejected.

## Variables

A `let` statement gives a name to a value.

- All variables of a document share one namespace. Defining a name twice is an error.
- Definitions are not ordered: a variable may be used before the statement that defines it.
- A definition that depends on itself, directly or through other variables, is an error.
- A path of one identifier that names a variable stands for the value of that variable. This takes
  precedence over unit structs and unit variants of the same name.
- `value.name` and `value.0` select a field of a struct value or an element of a tuple value. The base
  must be a variable or another selection.
- In a struct, `name` alone is short for `name: name`.

## Declarations

```ebnf
struct      = "struct", IDENT, ( "{", [ field_decls ], "}" | "(", [ types ], ")", ";" | ";" ) ;
enum        = "enum", IDENT, "{", [ variant, { ",", variant }, [ "," ] ], "}" ;
variant     = IDENT, [ "{", [ field_decls ], "}" | "(", [ types ], ")" ] ;
field_decls = field_decl, { ",", field_decl }, [ "," ] ;
field_decl  = IDENT, ":", TYPE, [ "=", value ] ;
types       = TYPE, { ",", TYPE }, [ "," ] ;
```

`TYPE` is any Rust type. Types are parsed but not checked: they document the value, and the Rust type the
document is read into decides what is accepted.

A declaration applies to the struct values of its name (`Name { ... }`) and, for an enum, to the values
written with the enum name (`Name::Variant ...`) or read into a Rust enum of that name. It is found in the
document itself or among the names the document imports.

- **Field names.** A value may only have the fields of the declaration.
- **Variant names.** A value may only name the variants of the declaration.
- **Defaults.** In a value that ends with a bare `..`, each declared field that is missing and has a default
  takes it. This also holds for a value used as the base of `..base`. Without `..`, defaults are not used.
  The default is an ordinary value, evaluated in the document of the declaration: it may use the variables
  and imports of that document.

A name can be declared or imported only once per document. Types and variables are separate: a variable
may have the name of a type.

## Modules

```ebnf
use        = "use", use_tree, ";" ;
use_tree   = IDENT, "::", use_tree | IDENT, [ "as", IDENT ] | "{", [ use_tree, { ",", use_tree }, [ "," ] ], "}" ;
```

A module is a document with a path, such as `user::address`. Modules come from an `RsonLoader`: `FsLoader`
maps `user::address` to `<root>/user/address.rson`, `MemoryLoader` holds texts by path. The package root is
the empty path; a document parsed from a string is the root, and a file `<root>/main.rson` is the module
`main`.

A `use` path starts with:

- `package`: the root of the package (`crate` is accepted as a synonym);
- `self`: the current module;
- `super`, possibly repeated: the parent module;
- anything else: a child of the current module, as with `self::`.

The last name of a path is looked up first as a type declared in the module named by the rest of the path,
then as a module. `path::{self}` always means the module `path`. Glob imports (`*`) and paths with a leading
`::` are not supported.

- An imported type is used like a type declared in the document.
- An imported module is used like a variable whose value is the trailing value of that module; fields can
  be selected from it (`address.city`). A module without a trailing value cannot be used this way.
- Variables are private: `let` names cannot be imported.
- All modules named by `use` statements are loaded when the entry document is parsed, including the ones
  imported by other modules. Modules may import each other.

## Types

The left column is the type as Serde sees it; the right column is what is accepted for it.

| Type                  | Accepted values                                                                    |
| --------------------- | ---------------------------------------------------------------------------------- |
| `bool`                | `true`, `false`                                                                    |
| integer               | integer literal, optionally negated; `b'a'` for `u8`                               |
| float                 | float or integer literal, optionally negated; `f64::NAN`, `f64::INFINITY`, `f64::NEG_INFINITY` (or `f32::`) |
| `char`                | char literal                                                                       |
| string                | string literal                                                                     |
| bytes                 | byte string literal, or an array of integers                                       |
| `Option<T>`           | `None`; `Some(value)`; a value of `T`                                              |
| unit `()`             | `()`                                                                               |
| unit struct `S`       | `S`                                                                                |
| newtype struct `S(T)` | `S(value)`                                                                         |
| tuple struct          | `S(value, ...)` with exactly as many values as the struct has fields               |
| struct                | `S { field: value, ... }`; ranges for the range types, see below                   |
| tuple, `[T; N]`       | `(value, ...)` or `[value, ...]` with exactly as many values as the type has       |
| sequence              | `[value, ...]`                                                                     |
| map                   | `map! { key: value, ... }`; an array or tuple of `(key, value)` pairs; a struct value, whose field names become string keys |
| enum `E`              | `E::Variant ...` or `Variant ...`, in the form of a unit struct, newtype struct, tuple struct or struct; a unit variant may also be a string literal with its name |

Details:

- **Numbers.** A literal that does not fit the type is an error. A type suffix must name the target type
  (`usize` and `isize` are accepted for 64-bit targets). Negative numbers are a literal with a leading `-`.
- **Options.** `Some` is optional: any value other than `None` and `Some(...)` is taken as the content.
  For nested options `Some(None)` is the outer `Some` holding an inner `None`.
- **Names.** The name of a struct, and the enum name of a variant when it is given, must match the Rust
  type (after `#[serde(rename)]`). `r#name` and `name` are the same name. `None` and `Some(...)` always
  mean an `Option`; a unit struct or variant called `None`, or a newtype called `Some`, is written
  `r#None`, `r#Some(...)`.
- **Structs.** Fields may come in any order. Unknown fields are ignored unless the type uses
  `#[serde(deny_unknown_fields)]`. `..value` supplies the fields that are not listed from another struct
  value. A bare `..` supplies nothing: the remaining fields must have defaults in the Rust type.
- **Tuples.** `(value)` is a parenthesized value, not a tuple; a tuple of one element is `(value,)`.
- **Ranges.** `a..b`, `a..=b`, `a..`, `..b`, `..=b` stand for `Range`, `RangeInclusive`, `RangeFrom`,
  `RangeTo`, `RangeToInclusive`. The struct form (`Range { start: a, end: b }`) is accepted too. A range
  that is itself a bound of a range must be parenthesized.

## Comments

`//` to the end of the line and `/* ... */`, which may be nested. Outer doc comments (`///`, `/** */`) are accepted
where Rust accepts attributes and are ignored; inner doc comments (`//!`) are an error.

## Limits

The nesting depth of a document is limited (128 by default, see `Options::recursion_limit`). The limit
counts nested brackets and, between two separators, every operator: a long chain such as `a.b.c.d...` is
as deep as the same number of nested brackets.

## Serialization

The serializer writes the forms from the table above, with these choices:

- `Some` is omitted, except around a `None`: `Some(None)`.
- Struct names are always written. Enum variants are written with the enum name (`E::Variant`); the pretty
  formatter can be told to omit it.
- Fixed-size arrays and tuples are written as tuples, sequences as arrays, maps as `map! { ... }`.
- Bytes (Serde's `serialize_bytes`, for example `serde_bytes`) are written as byte strings. A `Vec<u8>`
  without such a wrapper is a sequence of integers.
- Non-finite floats are written as `f64::NAN`, `f64::INFINITY`, `f64::NEG_INFINITY` (`f32::` for `f32`).
- Names that are Rust keywords, `None` and `Some` are written as raw identifiers. Names that are not
  identifiers are an error, as are `self`, `Self`, `super`, `crate` and `_`.
- A struct that contains a `#[serde(flatten)]` field is a map for Serde and is written as
  `map! { "field": value, ... }`.

## Self-describing types

Types that accept any value (`serde_json::Value`, the variants of `#[serde(untagged)]` enums, the content
of internally and adjacently tagged enums, fields next to a `#[serde(flatten)]` field) receive:

| Value                              | Seen as                                              |
| ---------------------------------- | ---------------------------------------------------- |
| `true`, numbers, chars, strings    | the corresponding primitive; type suffixes are ignored |
| byte string                        | bytes                                                |
| `None`                             | none                                                 |
| `Some(value)`                      | some                                                 |
| `()`                               | unit                                                 |
| `[...]`, `(a, b)`                  | sequence                                             |
| `map! { ... }`                     | map                                                  |
| `a..b` and the other ranges        | map with the keys `start` and `end` that are present |
| `Name { field: value }`            | map with string keys                                 |
| `Name(value)`                      | the value                                            |
| `Name(a, b)`                       | sequence                                             |
| `Name`                             | string `"Name"`                                      |
| `Enum::Variant`                    | string `"Variant"`                                   |
| `Enum::Variant(...)`, `Enum::Variant { ... }` | map with the single key `"Variant"`       |

Consequences:

- An enum variant inside such a type must be written with its enum name; without it, it is read as a
  struct of that name.
- A newtype struct is the same as its content there, so `Wrapper(1)` and `1` cannot be told apart.
- 128-bit integers that do not fit 64 bits are not supported by Serde's buffering in these types.
