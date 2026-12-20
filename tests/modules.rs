use std::collections::BTreeMap;
use std::path::PathBuf;

use rson_rs::de::loader::{FsLoader, MemoryLoader};
use rson_rs::{Position, RsonDeError, RsonDeErrorKind, de, from_file, from_str};
use serde::de::DeserializeOwned;
use serde_derive::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Default, PartialEq, Deserialize)]
struct Address {
    street: String,
    city: String,
    zip: u64,
}

#[derive(Debug, Default, PartialEq, Deserialize)]
enum UserRole {
    Admin,
    #[default]
    User,
    Guest,
}

#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct User {
    id: usize,
    name: String,
    email: String,
    is_active: bool,
    scores: Vec<i32>,
    address: Address,
    role: UserRole,
}

#[derive(Debug, PartialEq, Deserialize)]
struct Limits {
    min: u8,
    max: u8,
}

fn complex_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/rsons/complex")
}

fn load<T: DeserializeOwned>(loader: MemoryLoader, module: &str) -> Result<T, RsonDeError> {
    de::builder().with_loader(loader).from_module(module)?.deserialize()
}

fn message<T: DeserializeOwned + std::fmt::Debug>(loader: MemoryLoader, module: &str) -> String {
    load::<T>(loader, module).unwrap_err().to_string()
}

fn limits_loader(main: &str) -> MemoryLoader {
    MemoryLoader::new()
        .with_module(
            "limits",
            "let lowest = 1;\nstruct Limits {\n    min: u8 = lowest,\n    max: u8 = 9,\n}\nLimits { min: 2, max: 3 }",
        )
        .with_module("main", main)
}

#[test]
fn complex_example() {
    let users: Vec<User> = from_file(complex_dir().join("main.rson")).unwrap();

    assert_eq!(users, [
        User {
            id: 1,
            name: "Alice".to_string(),
            email: "alice@example.com".to_string(),
            is_active: false,
            scores: vec![98, 87, 92],
            address: Address {
                street: "123 Rust St.".to_string(),
                city: "Rustville".to_string(),
                zip: 10001,
            },
            role: UserRole::Guest,
        },
        User {
            id: 2,
            name: "Bob".to_string(),
            email: "bob@example.com".to_string(),
            is_active: false,
            scores: vec![98, 87, 92],
            address: Address {
                street: "456 Rust St.".to_string(),
                city: "Rustville".to_string(),
                zip: 10002,
            },
            role: UserRole::Admin,
        },
    ]);
}

#[test]
fn complex_example_modules() {
    let document = de::builder().from_file(complex_dir().join("main.rson")).unwrap();

    let mut paths: Vec<_> = document.package().module_paths().map(|path| path.join("::")).collect();
    paths.sort();
    assert_eq!(paths, ["main", "user", "user::address"]);

    let address: Address = document.deserialize_var("default_address").unwrap();
    assert_eq!(address.city, "Rustville");

    let address: Address = de::builder()
        .with_loader(FsLoader::new(complex_dir()))
        .from_module("user::address")
        .unwrap()
        .deserialize()
        .unwrap();
    assert_eq!(address.zip, 10001);

    let err = from_file::<Value>(complex_dir().join("missing.rson")).unwrap_err();
    assert!(matches!(err.kind, RsonDeErrorKind::Io(_)), "{err:?}");
}

#[test]
fn declarations_in_one_document() {
    let input = "
        struct Unit;
        struct Pair(i32, String);
        struct Limits { min: u8 = 1, max: u8 = 9 }
        enum Shape {
            Empty,
            Dot(i32, i32),
            Circle { radius: u32 = 1, filled: bool = false },
        }

        [
            Limits { .. },
            Limits { max: 5, .. },
            Limits { min: 2, max: 3 },
            Shape::Circle { .. },
            Shape::Circle { filled: true, .. },
            Shape::Dot(1, 2),
            Shape::Empty,
            Pair(1, \"a\"),
            Unit,
        ]
    ";

    assert_eq!(
        from_str::<Value>(input).unwrap(),
        json!([
            { "min": 1, "max": 9 },
            { "max": 5, "min": 1 },
            { "min": 2, "max": 3 },
            { "Circle": { "radius": 1, "filled": false } },
            { "Circle": { "filled": true, "radius": 1 } },
            { "Dot": [1, 2] },
            "Empty",
            [1, "a"],
            "Unit",
        ])
    );
}

#[test]
fn defaults_need_rest() {
    let input = |value: &str| format!("struct Limits {{ min: u8 = 1, max: u8 = 9 }}\n{value}");

    assert_eq!(from_str::<Limits>(&input("Limits { max: 5, .. }")).unwrap(), Limits {
        min: 1,
        max: 5
    });
    assert_eq!(
        from_str::<Limits>(&input("Limits { max: 5 }")).unwrap_err().to_string(),
        "2:1: Missing field `min` in struct `Limits`"
    );
    assert_eq!(
        from_str::<Limits>(&input("let base = Limits { min: 7, .. }; Limits { max: 5, ..base }")).unwrap(),
        Limits { min: 7, max: 5 }
    );
    assert_eq!(
        from_str::<Limits>(&input("let base = Limits { .. }; Limits { max: 5, ..base }")).unwrap(),
        Limits { min: 1, max: 5 }
    );

    assert_eq!(
        from_str::<Limits>("struct Limits { min: u8, max: u8 = 9 }\nLimits { .. }")
            .unwrap_err()
            .to_string(),
        "2:1: Missing field `min` in struct `Limits`"
    );
}

#[test]
fn declared_types_are_free_form() {
    let input = "
        struct Config {
            name: string = \"none\",
            scores: vec<i32> = [1, 2],
            nested: Option<HashMap<String, (u8, [u8; 2])>> = None,
            callback: &'static str = \"cb\",
        }
        Config { .. }
    ";
    assert_eq!(
        from_str::<Value>(input).unwrap(),
        json!({ "name": "none", "scores": [1, 2], "nested": null, "callback": "cb" })
    );
}

#[test]
fn undeclared_names() {
    let decls = "struct Limits { min: u8 = 1, max: u8 = 9 }\nenum Role { Admin, Member { level: u8 = 1 } }\n";
    let message = |value: &str| from_str::<Value>(&format!("{decls}{value}")).unwrap_err().to_string();

    assert_eq!(
        message("Limits { mni: 2, .. }"),
        "3:10: No field `mni` in declared struct `Limits`"
    );
    assert_eq!(
        message("let base = Limits { mni: 2, .. };\nLimits { max: 1, ..base }"),
        "3:21: No field `mni` in declared struct `Limits`"
    );
    assert_eq!(message("Role::Admn"), "3:7: No variant `Admn` in declared enum `Role`");
    assert_eq!(
        message("[Role::Guest(1)]"),
        "3:8: No variant `Guest` in declared enum `Role`"
    );
    assert_eq!(
        message("Role::Member { levle: 2 }"),
        "3:16: No field `levle` in declared struct `Role::Member`"
    );
    assert!(from_str::<Value>(&format!("{decls}Other {{ anything: 1 }}")).is_ok());

    #[derive(Debug, Deserialize)]
    #[allow(dead_code)]
    enum Role {
        Admin,
        Member { level: u8 },
        Guest,
    }

    let typed = |value: &str| from_str::<Role>(&format!("{decls}{value}")).map_err(|err| err.to_string());
    assert!(typed("Admin").is_ok());
    assert!(typed("Role::Member { .. }").is_ok());
    assert_eq!(
        typed("Guest").unwrap_err(),
        "3:1: No variant `Guest` in declared enum `Role`"
    );
    assert_eq!(
        typed("Role::Guest").unwrap_err(),
        "3:7: No variant `Guest` in declared enum `Role`"
    );
}

#[test]
fn duplicate_declarations() {
    assert_eq!(
        from_str::<Value>("struct A;\nenum A { B }\n1").unwrap_err().to_string(),
        "2:6: Name `A` is already defined"
    );

    let loader = limits_loader("use package::limits::Limits;\nstruct Limits;\n1");
    assert_eq!(
        message::<Value>(loader, "main"),
        "main:1:22: Name `Limits` is already defined"
    );

    let loader = limits_loader("use package::limits::Limits;\nuse package::limits::Limits;\n1");
    assert_eq!(
        message::<Value>(loader, "main"),
        "main:2:22: Name `Limits` is already defined"
    );

    let loader = limits_loader("use package::limits;\nlet limits = 1;\n1");
    assert_eq!(
        message::<Value>(loader, "main"),
        "main:1:14: Name `limits` is already defined"
    );
}

#[test]
fn imported_types() {
    let loader = limits_loader("use package::limits::Limits;\n[Limits { .. }, Limits { max: 5, .. }]");
    assert_eq!(load::<Vec<Limits>>(loader, "main").unwrap(), [
        Limits { min: 1, max: 9 },
        Limits { min: 1, max: 5 }
    ]);

    let loader = limits_loader("use super::limits::Limits as L;\nL { min: 4, .. }");
    assert_eq!(
        load::<BTreeMap<String, u8>>(loader, "main").unwrap(),
        BTreeMap::from([("min".to_string(), 4), ("max".to_string(), 9)])
    );

    let loader = limits_loader("use package::limits::Limits;\nLimits { mni: 1, .. }");
    assert_eq!(
        message::<Limits>(loader, "main"),
        "main:2:10: No field `mni` in declared struct `Limits`"
    );
}

#[test]
fn imported_module_values() {
    let loader = limits_loader("use package::limits;\nlimits");
    assert_eq!(load::<Limits>(loader, "main").unwrap(), Limits { min: 2, max: 3 });

    let loader = limits_loader("use package::limits::{self, Limits};\n[limits, Limits { min: limits.max, .. }]");
    assert_eq!(load::<Vec<Limits>>(loader, "main").unwrap(), [
        Limits { min: 2, max: 3 },
        Limits { min: 3, max: 9 }
    ]);

    let loader =
        limits_loader("use package::limits::{self as base, Limits};\nlet copy = base;\nLimits { max: 7, ..copy }");
    assert_eq!(load::<Limits>(loader, "main").unwrap(), Limits { min: 2, max: 7 });

    let loader = MemoryLoader::new()
        .with_module("city", "let name = \"Rustville\";\nCity { name, zip: codes.0 }")
        .with_module("main", "use package::city;\n(city.name, city)");
    let err = load::<(String, Value)>(loader.clone(), "main").unwrap_err();
    assert_eq!(err.to_string(), "city:2:19: Unknown variable `codes`");
    assert_eq!(err.module.as_deref(), Some(&vec!["city".to_string()]));

    let loader = loader.with_module("main", "use package::city;\ncity.name");
    assert_eq!(load::<String>(loader, "main").unwrap(), "Rustville");
}

#[test]
fn module_paths() {
    let loader = MemoryLoader::new()
        .with_module("", "use self::a::A;\nuse a::b::B;\n[A { .. }, B { .. }]")
        .with_module(
            "a",
            "use self::b::B;\nuse package::a::b;\nstruct A { b: B = b, n: u8 = 1 }",
        )
        .with_module(
            "a::b",
            "use super::A;\nuse super::super::a::A as Again;\nstruct B { n: u8 = 2 }\nB { n: 3 }",
        );

    assert_eq!(
        de::builder()
            .with_loader(loader.clone())
            .from_module("")
            .unwrap()
            .deserialize::<Value>()
            .unwrap(),
        json!([{ "b": { "n": 3 }, "n": 1 }, { "n": 2 }])
    );

    let document = de::builder()
        .with_loader(loader)
        .from_str("use a::A;\nuse package::a::b::{self, B};\n(A { n: 5, .. }, b, B { .. })")
        .unwrap();
    assert_eq!(
        document.deserialize::<Value>().unwrap(),
        json!([{ "n": 5, "b": { "n": 3 } }, { "n": 3 }, { "n": 2 }])
    );
}

#[test]
fn import_errors() {
    let loader = |main: &str| limits_loader(main);

    assert_eq!(
        message::<Value>(loader("use package::missing::Thing;\n1"), "main"),
        "main:1:23: Module `missing` not found"
    );
    assert_eq!(
        message::<Value>(loader("use package::missing;\n1"), "main"),
        "main:1:14: Module `missing` not found"
    );
    assert_eq!(
        message::<Value>(loader("use package::limits::Other;\n1"), "main"),
        "main:1:22: No type or module `Other` in module `limits`"
    );
    assert_eq!(
        message::<Value>(loader("use package::limits::lowest;\nlowest"), "main"),
        "main:1:22: No type or module `lowest` in module `limits`"
    );
    assert_eq!(
        message::<Value>(loader("use super::super::limits::Limits;\n1"), "main"),
        "main:1:12: Module `super` not found"
    );
    assert_eq!(
        message::<Value>(loader("use package::limits::{self, missing::{self}};\n1"), "main"),
        "main:1:29: Module `limits::missing` not found"
    );

    let err = from_str::<Value>("use helpers::Thing;\n1").unwrap_err();
    assert_eq!(err.kind, RsonDeErrorKind::ModuleNotFound("helpers".to_string()));
    assert_eq!(err.position(), Some(Position { line: 1, column: 14 }));

    let err = de::builder().from_module("main").unwrap_err();
    assert_eq!(err.kind, RsonDeErrorKind::ModuleNotFound("main".to_string()));

    let err = de::builder()
        .with_loader(MemoryLoader::new())
        .from_module("main")
        .unwrap_err();
    assert_eq!(err.kind, RsonDeErrorKind::ModuleNotFound("main".to_string()));
}

#[test]
fn errors_in_imported_modules() {
    let loader = MemoryLoader::new()
        .with_module("broken", "struct Broken {\n    a: u8 = ,\n}")
        .with_module("main", "use package::broken::Broken;\n1");
    assert!(message::<Value>(loader, "main").starts_with("broken:2:13: "));

    let loader = MemoryLoader::new()
        .with_module("types", "struct Empty;\nlet private = 1;")
        .with_module("main", "use package::types;\n[types]");
    assert_eq!(
        message::<Value>(loader, "main"),
        "main:2:2: Module `types` has no value"
    );

    let loader = MemoryLoader::new()
        .with_module("defaults", "struct Config { port: u16 = \"http\" }")
        .with_module("main", "use package::defaults::Config;\nConfig { .. }");
    assert_eq!(
        message::<BTreeMap<String, u16>>(loader, "main"),
        "defaults:1:29: Expected u16, found `\"http\"`"
    );

    let loader = MemoryLoader::new()
        .with_module("a", "use package::b;\n[b]")
        .with_module("b", "use package::a;\n[a]");
    assert_eq!(
        load::<Value>(loader, "a").unwrap_err().kind,
        RsonDeErrorKind::ExceededRecursionLimit
    );

    let loader = MemoryLoader::new()
        .with_module("a", "use package::b;\nb")
        .with_module("b", "use package::a;\na");
    let err = load::<Value>(loader, "a").unwrap_err();
    assert!(
        matches!(
            err.kind,
            RsonDeErrorKind::RecursiveVar(_) | RsonDeErrorKind::ExceededRecursionLimit
        ),
        "{err:?}"
    );
}

#[test]
fn cyclic_imports_of_types() {
    let loader = MemoryLoader::new()
        .with_module(
            "a",
            "use package::b::B;\nstruct A { b: B = B { .. }, n: u8 = 1 }\nA { .. }",
        )
        .with_module("b", "use package::a::A;\nstruct B { a: Option<A> = None }");

    assert_eq!(
        load::<Value>(loader, "a").unwrap(),
        json!({ "b": { "a": null }, "n": 1 })
    );
}
