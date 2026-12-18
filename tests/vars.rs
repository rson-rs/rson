use std::collections::BTreeMap;
use std::path::Path;

use rson_rs::de::error::RsonDeErrorKind;
use rson_rs::{de, ser};
use serde_derive::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, PartialEq, Deserialize, Serialize)]
struct Address {
    street: String,
    city: String,
    zip: u64,
}

#[derive(Debug, Default, Clone, PartialEq, Deserialize, Serialize)]
enum UserRole {
    Admin,
    #[default]
    User,
    Guest,
}

#[derive(Debug, Default, Clone, PartialEq, Deserialize, Serialize)]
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

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Point {
    x: i32,
    y: i32,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
enum Shape {
    Dot(Point),
    Line(Point, Point),
    Circle { center: Point, radius: u32 },
}

fn default_address() -> Address {
    Address {
        street: "123 Rust St.".to_string(),
        city: "Rustville".to_string(),
        zip: 10001,
    }
}

fn alice() -> User {
    User {
        id: 1,
        name: "Alice".to_string(),
        email: "alice@example.com".to_string(),
        is_active: false,
        scores: vec![98, 87, 92],
        address: default_address(),
        role: UserRole::User,
    }
}

fn bob() -> User {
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
    }
}

#[test]
fn variables_in_values() {
    assert_eq!(de::from_str::<u8>("let a = 5; a").unwrap(), 5);
    assert_eq!(de::from_str::<u8>("let a = 5; let b = a; let c = b; c").unwrap(), 5);
    assert_eq!(de::from_str::<Vec<i32>>("let a = 1; let b = -2; [a, b, a]").unwrap(), [
        1, -2, 1
    ]);
    assert_eq!(
        de::from_str::<(u8, String)>(r#"let s = "s"; let n = 1; (n, s)"#).unwrap(),
        (1, "s".to_string())
    );
    assert_eq!(de::from_str::<Option<u8>>("let a = 5; Some(a)").unwrap(), Some(5));
    assert_eq!(de::from_str::<Option<u8>>("let a = Some(5); a").unwrap(), Some(5));
    assert_eq!(de::from_str::<Vec<u8>>("let list = [1, 2]; list").unwrap(), [1, 2]);
}

#[test]
fn variables_in_structs_and_enums() {
    assert_eq!(
        de::from_str::<Point>("let x = 1; let other = 2; Point { x, y: other }").unwrap(),
        Point { x: 1, y: 2 }
    );
    assert_eq!(
        de::from_str::<Vec<Shape>>(
            "
            let origin = Point { x: 0, y: 0 };
            let end = Point { x: 3, y: origin.y };
            let radius = 5;
            let dot = Shape::Dot(origin);
            [
                dot,
                Shape::Line(origin, end),
                Shape::Circle { center: end, radius },
            ]
            "
        )
        .unwrap(),
        [
            Shape::Dot(Point { x: 0, y: 0 }),
            Shape::Line(Point { x: 0, y: 0 }, Point { x: 3, y: 0 }),
            Shape::Circle {
                center: Point { x: 3, y: 0 },
                radius: 5
            },
        ]
    );
}

#[test]
fn field_access() {
    let input = "
        let inner = (1, (2, 3));
        let line = Line { from: Point { x: 4, y: 5 }, to: Point { x: 6, y: inner.1.0 } };
        let to = line.to;
        [inner.0, inner.1.1, line.from.x, line.to.y, to.x]
    ";
    assert_eq!(de::from_str::<Vec<i32>>(input).unwrap(), [1, 3, 4, 2, 6]);
}

#[test]
fn struct_update() {
    let input = "
        let base = Point { x: 1, y: 2 };
        let moved = Point { x: 10, ..base };
        [base, moved, Point { ..moved }, Point { y: 20, ..moved }, Point { x: 0, y: 0, ..base }]
    ";
    assert_eq!(de::from_str::<Vec<Point>>(input).unwrap(), [
        Point { x: 1, y: 2 },
        Point { x: 10, y: 2 },
        Point { x: 10, y: 2 },
        Point { x: 10, y: 20 },
        Point { x: 0, y: 0 },
    ]);

    assert_eq!(
        de::from_str::<Point>("let pair = (Point { x: 1, y: 2 }, 0); Point { y: 5, ..pair.0 }").unwrap(),
        Point { x: 1, y: 5 }
    );
}

#[test]
fn struct_update_with_defaults() {
    assert_eq!(
        de::from_str::<User>(r#"User { id: 7, name: "Eve", .. }"#).unwrap(),
        User {
            id: 7,
            name: "Eve".to_string(),
            ..Default::default()
        }
    );
    assert_eq!(de::from_str::<User>("User { .. }").unwrap(), User::default());

    let err = de::from_str::<Point>("Point { x: 1, .. }").unwrap_err();
    assert_eq!(err.to_string(), "1:1: Missing field `y` in struct `Point`");

    let err = de::from_str::<Point>("let n = 5; Point { x: 1, ..n }").unwrap_err();
    assert_eq!(err.to_string(), "1:9: Expected struct, found `5`");
}

#[test]
fn deserialize_variables() {
    let input = r#"
        let city = "Rustville";
        let address = Address { street: "123 Rust St.", city, zip: 10001 };
        let zips = [address.zip, 10002];
    "#;
    let deserial = de::builder().from_str(input).unwrap();

    assert_eq!(deserial.deserialize_var::<String>("city").unwrap(), "Rustville");
    assert_eq!(
        deserial.deserialize_var::<Address>("address").unwrap(),
        default_address()
    );
    assert_eq!(deserial.deserialize_var::<Vec<u64>>("zips").unwrap(), [10001, 10002]);

    assert_eq!(
        deserial.deserialize_var::<u8>("unknown").unwrap_err().kind,
        RsonDeErrorKind::VarNotFound("unknown".to_string())
    );
    assert_eq!(
        deserial.deserialize::<u8>().unwrap_err().kind,
        RsonDeErrorKind::ReturnExprNotFound
    );
    assert_eq!(
        deserial.deserialize_var::<u8>("city").unwrap_err().to_string(),
        "2:20: Expected u8, found `\"Rustville\"`"
    );
}

#[test]
fn user_file() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/rsons/simple/user.rson");
    let input = std::fs::read_to_string(path).unwrap();
    let deserial = de::builder().from_str(input).unwrap();

    assert_eq!(deserial.deserialize_var::<String>("city").unwrap(), "Rustville");
    assert_eq!(
        deserial.deserialize_var::<Address>("default_address").unwrap(),
        default_address()
    );
    assert_eq!(deserial.deserialize_var::<User>("user").unwrap(), alice());
    assert_eq!(deserial.deserialize::<Vec<User>>().unwrap(), [alice(), bob()]);
}

#[test]
fn serialize_variable_statement() {
    assert_eq!(
        ser::compact().to_string_var("Rustville", "city").unwrap(),
        r#"let city="Rustville";"#
    );
    assert_eq!(
        ser::pretty().to_string_var("Rustville", "city").unwrap(),
        r#"let city = "Rustville";"#
    );
    assert_eq!(
        ser::compact().to_string_var(&Point { x: 1, y: 2 }, "p").unwrap(),
        "let p=Point{x:1,y:2};"
    );

    let mut buf = Vec::new();
    ser::compact().to_writer_var(&mut buf, &[1u8, 2], "pair").unwrap();
    assert_eq!(buf, b"let pair=(1,2);");
}

#[test]
fn substitute_struct_fields() {
    let address = default_address();

    assert_eq!(
        ser::compact()
            .with_vars([(["city"], "city")])
            .to_string(&address)
            .unwrap(),
        r#"Address{street:"123 Rust St.",city,zip:10001}"#
    );
    assert_eq!(
        ser::compact()
            .with_vars([(["city"], "default_city"), (["zip"], "codes.0")])
            .to_string(&address)
            .unwrap(),
        r#"Address{street:"123 Rust St.",city:default_city,zip:codes.0}"#
    );
    assert_eq!(
        ser::pretty()
            .with_vars([(["city"], "city")])
            .to_string(&address)
            .unwrap(),
        "Address {\n    street: \"123 Rust St.\",\n    city,\n    zip: 10001,\n}"
    );
}

#[test]
fn substitute_nested_locations() {
    let shapes = vec![
        Shape::Dot(Point { x: 0, y: 0 }),
        Shape::Line(Point { x: 0, y: 0 }, Point { x: 3, y: 0 }),
        Shape::Circle {
            center: Point { x: 3, y: 0 },
            radius: 5,
        },
    ];

    assert_eq!(
        ser::compact()
            .with_vars([
                (vec!["0", "0"], "origin"),
                (vec!["1", "0"], "origin"),
                (vec!["1", "1", "y"], "origin.y"),
                (vec!["2", "center"], "end"),
                (vec!["2", "radius"], "radius"),
            ])
            .to_string(&shapes)
            .unwrap(),
        "[Shape::Dot(origin),Shape::Line(origin,Point{x:3,y:origin.y}),Shape::Circle{center:end,radius}]"
    );
    assert_eq!(
        ser::compact()
            .with_vars([(vec!["0", "0", "x"], "x")])
            .to_string(&shapes[..1])
            .unwrap(),
        "[Shape::Dot(Point{x,y:0})]"
    );
    assert_eq!(
        ser::compact()
            .with_vars([(vec!["1"], "line")])
            .to_string(&shapes)
            .unwrap(),
        "[Shape::Dot(Point{x:0,y:0}),line,Shape::Circle{center:Point{x:3,y:0},radius:5}]"
    );
    assert_eq!(
        ser::compact()
            .with_vars([(Vec::<&str>::new(), "shapes")])
            .to_string(&shapes)
            .unwrap(),
        "shapes"
    );
}

#[test]
fn substitute_map_entries() {
    let map = BTreeMap::from([
        ("a".to_string(), Point { x: 1, y: 2 }),
        ("b".to_string(), Point { x: 3, y: 4 }),
    ]);

    assert_eq!(
        ser::compact()
            .with_vars([(vec!["\"a\"", ":"], "first"), (vec!["\"b\"", ":", "y"], "y")])
            .to_string(&map)
            .unwrap(),
        r#"map!{"a":first,"b":Point{x:3,y}}"#
    );
    assert_eq!(
        ser::compact()
            .with_vars([(vec!["\"b\""], "key")])
            .to_string(&map)
            .unwrap(),
        r#"map!{"a":Point{x:1,y:2},key:Point{x:3,y:4}}"#
    );
}

#[test]
fn substitute_struct_rest() {
    let point = Point { x: 1, y: 2 };

    assert_eq!(
        ser::compact()
            .with_vars([(vec!["..", "y"], "base")])
            .to_string(&point)
            .unwrap(),
        "Point{x:1,..base}"
    );
    assert_eq!(
        ser::compact()
            .with_vars([(vec!["..", "y"], "")])
            .to_string(&point)
            .unwrap(),
        "Point{x:1,..}"
    );
    assert_eq!(
        ser::compact()
            .with_vars([(vec!["..", "x", "y"], "base")])
            .to_string(&point)
            .unwrap(),
        "Point{..base}"
    );
    assert_eq!(
        ser::pretty()
            .with_vars([(vec!["..", "x"], "base")])
            .to_string(&point)
            .unwrap(),
        "Point {\n    y: 2,\n    ..base\n}"
    );
    assert_eq!(
        ser::compact()
            .with_vars([(vec!["0", "..", "x"], "base")])
            .to_string(&vec![Point { x: 1, y: 2 }, Point { x: 3, y: 4 }])
            .unwrap(),
        "[Point{y:2,..base},Point{x:3,y:4}]"
    );
}

#[test]
fn variables_are_consumed_by_serialization() {
    let point = Point { x: 1, y: 2 };
    let mut serial = ser::compact().with_vars([(["x"], "x")]);

    assert_eq!(serial.to_string(&point).unwrap(), "Point{x,y:2}");
    assert_eq!(serial.to_string(&point).unwrap(), "Point{x:1,y:2}");

    serial.add_vars([(["y"], "y")]).add_vars([(["x"], "a")]);
    assert_eq!(serial.to_string(&point).unwrap(), "Point{x:a,y}");
}

#[test]
fn document_with_variables_roundtrip() {
    let users = vec![alice(), bob()];

    for mut serial in [ser::pretty(), ser::pretty()] {
        let city_stmt = serial.to_string_var(&default_address().city, "city").unwrap();
        let default_address_stmt = serial
            .add_vars([(["city"], "city")])
            .to_string_var(&default_address(), "default_address")
            .unwrap();
        let user_stmt = serial
            .add_vars([(vec!["address"], "default_address"), (vec!["..", "role"], "")])
            .to_string_var(&alice(), "user")
            .unwrap();
        let users_stmt = serial
            .add_vars([
                (vec!["0"], "user"),
                (vec!["1", "address", "city"], "user.address.city"),
                (vec!["1", "..", "is_active", "scores"], "user"),
            ])
            .to_string(&users)
            .unwrap();

        let output = format!("{city_stmt}\n{default_address_stmt}\n{user_stmt}\n\n{users_stmt}");
        assert_eq!(
            output,
            r#"let city = "Rustville";
let default_address = Address {
    street: "123 Rust St.",
    city,
    zip: 10001,
};
let user = User {
    id: 1,
    name: "Alice",
    email: "alice@example.com",
    is_active: false,
    scores: [
        98,
        87,
        92,
    ],
    address: default_address,
    ..
};

[
    user,
    User {
        id: 2,
        name: "Bob",
        email: "bob@example.com",
        address: Address {
            street: "456 Rust St.",
            city: user.address.city,
            zip: 10002,
        },
        role: UserRole::Admin,
        ..user
    },
]"#
        );

        let deserial = de::builder().from_str(&output).unwrap();
        assert_eq!(
            deserial.deserialize_var::<Address>("default_address").unwrap(),
            default_address()
        );
        assert_eq!(deserial.deserialize_var::<User>("user").unwrap(), alice());
        assert_eq!(deserial.deserialize::<Vec<User>>().unwrap(), users);
    }
}
