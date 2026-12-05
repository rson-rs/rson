use std::collections::{BTreeMap, HashMap};
use std::fmt::{self, Debug};

use rson_rs::ser::formatter::PrettyFormatter;
use rson_rs::{de, ser};
use serde::de::{DeserializeOwned, SeqAccess, Visitor};
use serde::{Deserializer, Serializer};
use serde_derive::{Deserialize, Serialize};
use serde_json::json;

fn serialize_all<T: serde::Serialize>(value: &T) -> Vec<String> {
    let no_trailing_comma = PrettyFormatter::new().with_use_trailing_comma(false);
    let explicit_some = PrettyFormatter::new().with_explicit_some(true);

    vec![
        ser::to_string_compact(value).unwrap(),
        ser::to_string_pretty(value).unwrap(),
        ser::builder(no_trailing_comma).to_string(value).unwrap(),
        ser::builder(explicit_some).to_string(value).unwrap(),
    ]
}

fn roundtrip<T: serde::Serialize + DeserializeOwned + PartialEq + Debug>(value: T) {
    for serial in serialize_all(&value) {
        let deserial: T = de::from_str(&serial).unwrap_or_else(|err| panic!("{err}\n{serial}"));
        assert_eq!(value, deserial, "{serial}");
    }
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Unit;

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Point {
    x: i32,
    y: i32,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Options {
    nested: Option<Option<u8>>,
    plain: Option<String>,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
enum Untagged {
    Int(i64),
    Text(String),
    List(Vec<u8>),
    Point { x: i32, y: i32 },
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind")]
enum Shape {
    Circle { radius: f64 },
    Square { side: u32 },
    Empty,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Flattened {
    id: u8,
    #[serde(flatten)]
    point: Point,
}

#[derive(Debug, PartialEq)]
struct Bytes(Vec<u8>);

impl serde::Serialize for Bytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(&self.0)
    }
}

impl<'de> serde::Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct BytesVisitor;

        impl<'de> Visitor<'de> for BytesVisitor {
            type Value = Bytes;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("bytes")
            }

            fn visit_bytes<E>(self, value: &[u8]) -> Result<Bytes, E> {
                Ok(Bytes(value.to_vec()))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Bytes, A::Error> {
                let mut bytes = Vec::new();
                while let Some(byte) = seq.next_element()? {
                    bytes.push(byte);
                }
                Ok(Bytes(bytes))
            }
        }

        deserializer.deserialize_bytes(BytesVisitor)
    }
}

#[test]
fn top_level_map() {
    roundtrip(HashMap::<u8, u8>::new());
    roundtrip(BTreeMap::from([(1u8, 'a')]));
    roundtrip(BTreeMap::from([
        ("a::b: c".to_string(), vec![1u8, 2]),
        ("d, e".to_string(), vec![]),
    ]));
    roundtrip(BTreeMap::from([
        (1u8, Point { x: 1, y: -2 }),
        (2, Point { x: 3, y: 4 }),
    ]));
    roundtrip(vec![BTreeMap::from([(1u8, BTreeMap::from([(2u8, 3u8)]))])]);
}

#[test]
fn map_with_vars() {
    let map: BTreeMap<u8, Point> =
        de::from_str("let x = 5; let p = Point { x, y: 1 }; let k = 2; map!{ 1: p, k: Point { y: p.x, ..p } }")
            .unwrap();
    assert_eq!(
        map,
        BTreeMap::from([(1, Point { x: 5, y: 1 }), (2, Point { x: 5, y: 5 })])
    );

    let map: BTreeMap<u8, u8> = de::from_str("let m = map!{ 1: 2 }; m").unwrap();
    assert_eq!(map, BTreeMap::from([(1, 2)]));
}

#[test]
fn single_element_tuple() {
    assert_eq!(ser::to_string_compact(&(1u8,)).unwrap(), "(1,)");
    roundtrip((1u8,));
    roundtrip(((1u8,), ("a".to_string(),)));
    roundtrip((Unit,));
}

#[test]
fn fixed_size_array() {
    roundtrip([1u8, 2, 3]);
    roundtrip([[1u8]]);
    assert_eq!(de::from_str::<[u8; 2]>("[1, 2]").unwrap(), [1, 2]);
}

#[test]
fn tuple_length_is_checked() {
    assert!(de::from_str::<(u8, u8)>("(1, 2, 3)").is_err());
    assert!(de::from_str::<(u8, u8)>("(1,)").is_err());
    assert!(de::from_str::<[u8; 2]>("[1, 2, 3]").is_err());
}

#[test]
fn unit_requires_empty_tuple() {
    roundtrip(());
    assert!(de::from_str::<()>("whatever").is_err());
    assert!(de::from_str::<()>("Unit").is_err());
    assert!(de::from_str::<Unit>("Other").is_err());
}

#[test]
fn non_finite_floats() {
    assert_eq!(ser::to_string_compact(&f64::NAN).unwrap(), "f64::NAN");
    assert_eq!(ser::to_string_compact(&f32::NEG_INFINITY).unwrap(), "f32::NEG_INFINITY");

    roundtrip(f64::INFINITY);
    roundtrip(f64::NEG_INFINITY);
    roundtrip(f32::INFINITY);
    roundtrip(f32::NEG_INFINITY);
    roundtrip(vec![f64::MAX, f64::MIN, f64::MIN_POSITIVE, 0.0, -0.5, 1e300]);
    roundtrip(vec![f32::MAX, f32::MIN, 0.1, -1e-10]);

    for serial in serialize_all(&f64::NAN) {
        assert!(de::from_str::<f64>(&serial).unwrap().is_nan());
    }
    for serial in serialize_all(&f32::NAN) {
        assert!(de::from_str::<f32>(&serial).unwrap().is_nan());
    }
}

#[test]
fn float_from_integer_literal() {
    assert_eq!(de::from_str::<f64>("1").unwrap(), 1.0);
    assert_eq!(de::from_str::<f32>("-2").unwrap(), -2.0);
    assert_eq!(de::from_str::<Vec<f64>>("[1, 2.5, -3]").unwrap(), [1.0, 2.5, -3.0]);
}

#[test]
fn integer_limits() {
    roundtrip((i8::MIN, i16::MIN, i32::MIN, i64::MIN, i128::MIN));
    roundtrip((i8::MAX, i16::MAX, i32::MAX, i64::MAX, i128::MAX));
    roundtrip((u8::MAX, u16::MAX, u32::MAX, u64::MAX, u128::MAX));

    assert!(de::from_str::<i8>("-129").is_err());
    assert!(de::from_str::<i8>("128").is_err());
    assert!(de::from_str::<u8>("-1").is_err());
    assert!(de::from_str::<u8>("256").is_err());
    assert_eq!(de::from_str::<u8>("0xff").unwrap(), 255);
}

#[test]
fn nested_options() {
    assert_eq!(ser::to_string_compact(&Some(None::<u8>)).unwrap(), "Some(None)");
    assert_eq!(ser::to_string_compact(&Some(Some(5u8))).unwrap(), "5");

    roundtrip(None::<Option<u8>>);
    roundtrip(Some(None::<u8>));
    roundtrip(Some(Some(5u8)));
    roundtrip(Some(Some(None::<u8>)));
    roundtrip(Some(None::<Option<u8>>));
    roundtrip(Some(Some(Some(1u8))));
    roundtrip(Some(vec![None, Some(1u8)]));
    roundtrip(vec![
        Options {
            nested: Some(None),
            plain: None,
        },
        Options {
            nested: None,
            plain: Some("None".to_string()),
        },
        Options {
            nested: Some(Some(0)),
            plain: Some(String::new()),
        },
    ]);
}

#[test]
fn parenthesized_values() {
    assert_eq!(de::from_str::<u8>("(5)").unwrap(), 5);
    assert_eq!(de::from_str::<Vec<i8>>("[(1), (-2)]").unwrap(), [1, -2]);
}

#[test]
fn bytes() {
    roundtrip(Bytes(b"ab\0".to_vec()));
    roundtrip(Bytes(vec![]));
    assert_eq!(de::from_str::<Bytes>(r#"b"ab""#).unwrap(), Bytes(b"ab".to_vec()));
    assert!(de::from_str::<&[u8]>(r#"b"ab""#).is_err());
}

#[test]
fn untagged_enum() {
    roundtrip(vec![
        Untagged::Int(-5),
        Untagged::Int(7),
        Untagged::Text("text".to_string()),
        Untagged::List(vec![1, 2]),
        Untagged::Point { x: 1, y: -1 },
    ]);
}

#[test]
fn internally_tagged_enum() {
    roundtrip(vec![
        Shape::Circle { radius: 1.5 },
        Shape::Square { side: 2 },
        Shape::Empty,
    ]);
    assert_eq!(
        de::from_str::<Shape>(r#"let side = 3; Shape { kind: "Square", side }"#).unwrap(),
        Shape::Square { side: 3 }
    );
}

#[test]
fn flattened_struct() {
    roundtrip(Flattened {
        id: 1,
        point: Point { x: 2, y: -3 },
    });
    assert_eq!(
        de::from_str::<Flattened>("let point = Point { x: 2, y: 3 }; Flattened { id: 1, ..point }").unwrap(),
        Flattened {
            id: 1,
            point: Point { x: 2, y: 3 },
        }
    );
}

#[test]
fn self_describing_value() {
    let value: serde_json::Value = de::from_str(
        r#"
        let name = "rson";
        [
            1, -2, 1.5, "text", 'c', true, None, Some(3), (), (1, "a"), name,
            map!{ "key": [name] },
            Point { x: 1, y: 2 },
            Wrapper(4),
            Pair(5, 6),
            Enum::Variant,
        ]
        "#,
    )
    .unwrap();

    assert_eq!(
        value,
        json!([
            1, -2, 1.5, "text", "c", true, null, 3, null, [1, "a"], "rson",
            { "key": ["rson"] },
            { "x": 1, "y": 2 },
            4,
            [5, 6],
            "Variant",
        ])
    );
}

#[test]
fn variable_chains() {
    let input = "let c = Point { x: 1, y: 2 }; let b = Point { x: c.x, y: 3 }; let a = Point { x: b.x, y: 4 }; a.x";
    assert_eq!(de::from_str::<i32>(input).unwrap(), 1);

    assert_eq!(de::from_str::<Option<u8>>("let x = None; let y = x; y").unwrap(), None);
    assert_eq!(de::from_str::<Unit>("let x = Unit; let y = x; y").unwrap(), Unit);
    assert_eq!(de::from_str::<(u8, u8)>("let t = (1, 2); (t.1, t.0)").unwrap(), (2, 1));
    assert_eq!(
        de::from_str::<Point>("let a = Point { x: 1, y: 2 }; let b = Point { x: 3, ..a }; Point { y: 5, ..b }")
            .unwrap(),
        Point { x: 3, y: 5 }
    );
}
