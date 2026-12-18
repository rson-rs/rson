use std::collections::BTreeMap;
use std::fmt::Debug;
use std::ops::{Range, RangeFrom, RangeInclusive, RangeTo};

use rson_rs::ser::formatter::PrettyFormatter;
use rson_rs::{from_str, ser, to_string_compact, to_string_pretty};
use serde::de::DeserializeOwned;
use serde::{Deserializer, Serializer};
use serde_derive::{Deserialize, Serialize};

fn formatters() -> Vec<PrettyFormatter<'static>> {
    vec![
        PrettyFormatter::new(),
        PrettyFormatter::new().with_use_trailing_comma(false),
        PrettyFormatter::new().with_compact_arrays(true),
        PrettyFormatter::new().with_compact_tuples(true),
        PrettyFormatter::new().with_compact_structs(true),
        PrettyFormatter::new().with_compact_maps(true),
        PrettyFormatter::new().with_depth_limit(0),
        PrettyFormatter::new().with_depth_limit(1),
        PrettyFormatter::new()
            .with_depth_limit(2)
            .with_use_trailing_comma(false),
        PrettyFormatter::new()
            .with_compact_arrays(true)
            .with_compact_tuples(true)
            .with_compact_structs(true)
            .with_compact_maps(true)
            .with_explicit_some(true),
    ]
}

fn roundtrip<T: serde::Serialize + DeserializeOwned + PartialEq + Debug>(value: T) {
    let mut serials = vec![to_string_compact(&value).unwrap()];
    serials.extend(
        formatters()
            .into_iter()
            .map(|formatter| ser::builder(formatter).to_string(&value).unwrap()),
    );

    for serial in serials {
        let deserial: T = from_str(&serial).unwrap_or_else(|err| panic!("{err}\n{serial}"));
        assert_eq!(value, deserial, "{serial}");
    }
}

fn pretty<T: serde::Serialize>(formatter: PrettyFormatter, value: &T) -> String {
    ser::builder(formatter).to_string(value).unwrap()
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

        impl serde::de::Visitor<'_> for BytesVisitor {
            type Value = Bytes;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("bytes")
            }

            fn visit_bytes<E>(self, value: &[u8]) -> Result<Bytes, E> {
                Ok(Bytes(value.to_vec()))
            }
        }

        deserializer.deserialize_bytes(BytesVisitor)
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
struct Point {
    x: i32,
    y: i32,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
enum Shape {
    Empty,
    Dot(Point),
    Line(Point, Point),
    Circle { center: Point, radius: u32 },
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
struct Scene {
    name: String,
    scores: Vec<i32>,
    origin: Point,
    size: (u32, u32),
    single: (u8,),
    shapes: Vec<Shape>,
    tags: BTreeMap<String, Option<u8>>,
    empty_list: Vec<u8>,
    empty_map: BTreeMap<u8, u8>,
    unit: (),
}

fn scene() -> Scene {
    Scene {
        name: "main".to_string(),
        scores: vec![98, 87, 92],
        origin: Point { x: 0, y: -1 },
        size: (640, 480),
        single: (7,),
        shapes: vec![
            Shape::Empty,
            Shape::Dot(Point { x: 1, y: 2 }),
            Shape::Line(Point { x: 1, y: 2 }, Point { x: 3, y: 4 }),
            Shape::Circle {
                center: Point { x: 5, y: 6 },
                radius: 7,
            },
        ],
        tags: BTreeMap::from([("a".to_string(), Some(1)), ("b".to_string(), None)]),
        empty_list: vec![],
        empty_map: BTreeMap::new(),
        unit: (),
    }
}

#[test]
fn byte_strings() {
    assert_eq!(to_string_compact(&Bytes(b"ab".to_vec())).unwrap(), r#"b"ab""#);
    assert_eq!(
        to_string_pretty(&Bytes(b"\0\"\\\n\xff'".to_vec())).unwrap(),
        r#"b"\x00\"\\\n\xff\'""#
    );

    roundtrip(Bytes(vec![]));
    roundtrip(Bytes((0..=255).collect()));
    roundtrip(vec![Bytes(b"a".to_vec()), Bytes(b"b\"c".to_vec())]);
    assert_eq!(from_str::<Bytes>(r##"br#"a"b"#"##).unwrap(), Bytes(b"a\"b".to_vec()));
}

#[test]
fn byte_literals() {
    assert_eq!(from_str::<u8>("b'a'").unwrap(), 97);
    assert_eq!(from_str::<Vec<u8>>(r"[b'a', b'\n', b'\xff', 1]").unwrap(), [
        97, 10, 255, 1
    ]);
    assert_eq!(
        from_str::<u16>("b'a'").unwrap_err().to_string(),
        "1:1: Expected u16, found `b'a'`"
    );
    assert_eq!(
        from_str::<char>("b'a'").unwrap_err().to_string(),
        "1:1: Expected char, found `b'a'`"
    );
    assert_eq!(from_str::<serde_json::Value>("b'a'").unwrap(), serde_json::json!(97));
}

#[test]
fn number_suffixes() {
    assert_eq!(from_str::<u8>("5u8").unwrap(), 5);
    assert_eq!(from_str::<i64>("-5i64").unwrap(), -5);
    assert_eq!(from_str::<usize>("5usize").unwrap(), 5);
    assert_eq!(from_str::<isize>("-5isize").unwrap(), -5);
    assert_eq!(from_str::<u128>("5u128").unwrap(), 5);
    assert_eq!(from_str::<f32>("1.5f32").unwrap(), 1.5);
    assert_eq!(from_str::<f64>("-1.5f64").unwrap(), -1.5);
    assert_eq!(from_str::<f64>("1f64").unwrap(), 1.0);
    assert_eq!(from_str::<f64>("1e3f64").unwrap(), 1000.0);
    assert_eq!(
        from_str::<serde_json::Value>("[5u8, 1.5f32]").unwrap(),
        serde_json::json!([5, 1.5])
    );

    assert_eq!(
        from_str::<i32>("5u8").unwrap_err().to_string(),
        "1:1: Expected i32, found `5u8`"
    );
    assert_eq!(
        from_str::<u8>("5i8").unwrap_err().to_string(),
        "1:1: Expected u8, found `5i8`"
    );
    assert_eq!(
        from_str::<u64>("5isize").unwrap_err().to_string(),
        "1:1: Expected u64, found `5isize`"
    );
    assert_eq!(
        from_str::<f64>("1.5f32").unwrap_err().to_string(),
        "1:1: Expected f64, found `1.5f32`"
    );
    assert_eq!(
        from_str::<f32>("1u8").unwrap_err().to_string(),
        "1:1: Expected f32, found `1u8`"
    );
    assert_eq!(
        from_str::<u8>("5abc").unwrap_err().to_string(),
        "1:1: Expected u8, found `5abc`"
    );
}

#[test]
fn ranges() {
    assert_eq!(to_string_compact(&(1..5)).unwrap(), "1..5");
    assert_eq!(to_string_compact(&(1..=5)).unwrap(), "1..=5");
    assert_eq!(to_string_compact(&(1..)).unwrap(), "1..");
    assert_eq!(to_string_compact(&(..5)).unwrap(), "..5");
    assert_eq!(to_string_compact(&(-5..-1)).unwrap(), "-5..-1");
    assert_eq!(to_string_compact(&(0.5..1.5)).unwrap(), "0.5..1.5");
    assert_eq!(to_string_compact(&((1..2)..(3..4))).unwrap(), "(1..2)..(3..4)");
    assert_eq!(to_string_compact(&((1..)..=(3..))).unwrap(), "(1..)..=(3..)");
    assert_eq!(
        to_string_pretty(&vec![1..5, 6..7]).unwrap(),
        "[\n    1..5,\n    6..7,\n]"
    );
    assert_eq!(
        to_string_compact(&(Point { x: 1, y: 2 }..Point { x: 3, y: 4 })).unwrap(),
        "Point{x:1,y:2}..Point{x:3,y:4}"
    );

    roundtrip(1u8..5);
    roundtrip(-5i8..=-1);
    roundtrip(1u8..);
    roundtrip(..5u8);
    roundtrip(0.5f64..1.5);
    roundtrip((1u8..2)..(3..4));
    roundtrip((1u8..)..=(3..));
    roundtrip((1u8, 2u8)..(3, 4));
    roundtrip(Point { x: 1, y: 2 }..Point { x: 3, y: 4 });
    roundtrip(Some(1u8..5));
    roundtrip(vec![(1u8..5, 'a'), (6..7, 'b')]);
    roundtrip(BTreeMap::from([("a".to_string(), 1u8..5), ("b".to_string(), 6..7)]));
    roundtrip(vec![1u8.., 2..]);
}

#[test]
fn ranges_from_text() {
    assert_eq!(from_str::<Range<u8>>("1..5").unwrap(), 1..5);
    assert_eq!(from_str::<Range<u8>>("Range { start: 1, end: 5 }").unwrap(), 1..5);
    assert_eq!(from_str::<RangeInclusive<i8>>("-1..=1").unwrap(), -1..=1);
    assert_eq!(from_str::<RangeFrom<u8>>("1..").unwrap(), 1..);
    assert_eq!(from_str::<RangeTo<u8>>("..5").unwrap(), ..5);
    assert_eq!(from_str::<Range<u8>>("let a = 1; let b = 5; a..b").unwrap(), 1..5);
    assert_eq!(from_str::<Range<u8>>("let r = 1..5; r").unwrap(), 1..5);
    assert_eq!(
        from_str::<u8>("let r = 1..5; r.end").unwrap_err().to_string(),
        "1:17: No field `end` in `1..5`"
    );
    assert_eq!(
        from_str::<serde_json::Value>("[1..5, ..=2, 3..]").unwrap(),
        serde_json::json!([{ "start": 1, "end": 5 }, { "end": 2 }, { "start": 3 }])
    );

    assert_eq!(
        from_str::<Range<u8>>("1..=5").unwrap_err().to_string(),
        "1:1: Expected struct `Range`, found `1..=5`"
    );
    assert_eq!(
        from_str::<RangeInclusive<u8>>("1..").unwrap_err().to_string(),
        "1:1: Expected struct `RangeInclusive`, found `1..`"
    );
    assert_eq!(
        from_str::<Point>("1..5").unwrap_err().to_string(),
        "1:1: Expected struct `Point`, found `1..5`"
    );
    assert_eq!(
        from_str::<Range<u8>>("1..true").unwrap_err().to_string(),
        "1:4: Expected u8, found `true`"
    );
    assert_eq!(
        from_str::<u8>("1..5").unwrap_err().to_string(),
        "1:1: Expected u8, found `1..5`"
    );
}

#[test]
fn structs_named_like_ranges() {
    mod custom {
        use serde_derive::{Deserialize, Serialize};

        #[derive(Debug, PartialEq, Deserialize, Serialize)]
        pub struct Range {
            pub from: u8,
            pub to: u8,
        }

        #[derive(Debug, PartialEq, Deserialize, Serialize)]
        pub struct RangeFrom {
            #[serde(skip_serializing_if = "Option::is_none", default)]
            pub start: Option<u8>,
        }

        #[derive(Debug, PartialEq, Deserialize, Serialize)]
        pub struct RangeTo {
            pub start: u8,
        }
    }

    assert_eq!(
        to_string_compact(&custom::Range { from: 1, to: 2 }).unwrap(),
        "Range{from:1,to:2}"
    );
    roundtrip(custom::Range { from: 1, to: 2 });
    roundtrip((1u8..2, custom::Range { from: 1, to: 2 }));

    assert_eq!(
        to_string_compact(&custom::RangeFrom { start: None }).unwrap(),
        "RangeFrom{}"
    );
    roundtrip(custom::RangeFrom { start: None });
    assert_eq!(to_string_compact(&custom::RangeFrom { start: Some(1) }).unwrap(), "1..");
    roundtrip(custom::RangeFrom { start: Some(1) });

    assert_eq!(
        to_string_compact(&custom::RangeTo { start: 1 }).unwrap(),
        "RangeTo{start:1}"
    );
    roundtrip(custom::RangeTo { start: 1 });
}

#[test]
fn pretty_roundtrip() {
    roundtrip(scene());
    roundtrip(vec![vec![vec![1u8, 2], vec![]], vec![]]);
    roundtrip(((1u8,), ((2u8,),), [(3u8, 4u8)]));
}

#[test]
fn pretty_newtype() {
    assert_eq!(
        to_string_pretty(&Shape::Dot(Point { x: 1, y: 2 })).unwrap(),
        "Shape::Dot(Point {\n    x: 1,\n    y: 2,\n})"
    );
    assert_eq!(
        to_string_pretty(&Some(Some(Shape::Dot(Point { x: 1, y: 2 })))).unwrap(),
        "Shape::Dot(Point {\n    x: 1,\n    y: 2,\n})"
    );
    assert_eq!(
        to_string_pretty(&vec![Shape::Dot(Point { x: 1, y: 2 })]).unwrap(),
        "[\n    Shape::Dot(Point {\n        x: 1,\n        y: 2,\n    }),\n]"
    );
}

#[test]
fn pretty_compact_arrays() {
    let formatter = PrettyFormatter::new().with_compact_arrays(true);

    assert_eq!(pretty(formatter, &vec![98, 87, 92]), "[98, 87, 92]");
    assert_eq!(pretty(formatter, &Vec::<u8>::new()), "[]");
    assert_eq!(pretty(formatter, &vec![vec![1, 2], vec![3]]), "[[1, 2], [3]]");
    assert_eq!(
        pretty(formatter, &scene()),
        r#"Scene {
    name: "main",
    scores: [98, 87, 92],
    origin: Point {
        x: 0,
        y: -1,
    },
    size: (
        640,
        480,
    ),
    single: (
        7,
    ),
    shapes: [Shape::Empty, Shape::Dot(Point {
        x: 1,
        y: 2,
    }), Shape::Line(
        Point {
            x: 1,
            y: 2,
        },
        Point {
            x: 3,
            y: 4,
        },
    ), Shape::Circle {
        center: Point {
            x: 5,
            y: 6,
        },
        radius: 7,
    }],
    tags: map! {
        "a": 1,
        "b": None,
    },
    empty_list: [],
    empty_map: map! {},
    unit: (),
}"#
    );
}

#[test]
fn pretty_compact_kinds() {
    let point = Point { x: 1, y: 2 };

    let formatter = PrettyFormatter::new().with_compact_structs(true);
    assert_eq!(pretty(formatter, &point), "Point { x: 1, y: 2 }");
    assert_eq!(
        pretty(formatter, &Shape::Circle {
            center: point.clone(),
            radius: 3
        }),
        "Shape::Circle { center: Point { x: 1, y: 2 }, radius: 3 }"
    );
    assert_eq!(
        pretty(formatter, &vec![point.clone(), point.clone()]),
        "[\n    Point { x: 1, y: 2 },\n    Point { x: 1, y: 2 },\n]"
    );

    let formatter = PrettyFormatter::new().with_compact_tuples(true);
    assert_eq!(pretty(formatter, &(1, "a", (2,))), r#"(1, "a", (2,))"#);
    assert_eq!(
        pretty(formatter, &Shape::Line(point.clone(), point.clone())),
        "Shape::Line(Point {\n    x: 1,\n    y: 2,\n}, Point {\n    x: 1,\n    y: 2,\n})"
    );

    let formatter = PrettyFormatter::new().with_compact_maps(true);
    assert_eq!(
        pretty(formatter, &BTreeMap::from([(1, 'a'), (2, 'b')])),
        "map! { 1: 'a', 2: 'b' }"
    );
    assert_eq!(pretty(formatter, &BTreeMap::<u8, u8>::new()), "map! {}");

    let formatter = PrettyFormatter::new()
        .with_compact_arrays(true)
        .with_compact_tuples(true)
        .with_compact_structs(true)
        .with_compact_maps(true);
    assert_eq!(
        pretty(formatter, &scene()),
        concat!(
            r#"Scene { name: "main", scores: [98, 87, 92], origin: Point { x: 0, y: -1 }, size: (640, 480), "#,
            r#"single: (7,), shapes: [Shape::Empty, Shape::Dot(Point { x: 1, y: 2 }), "#,
            r#"Shape::Line(Point { x: 1, y: 2 }, Point { x: 3, y: 4 }), "#,
            r#"Shape::Circle { center: Point { x: 5, y: 6 }, radius: 7 }], "#,
            r#"tags: map! { "a": 1, "b": None }, empty_list: [], empty_map: map! {}, unit: () }"#,
        )
    );
}

#[test]
fn pretty_depth_limit() {
    let formatter = PrettyFormatter::new().with_depth_limit(1);
    assert_eq!(
        pretty(formatter, &scene()),
        r#"Scene {
    name: "main",
    scores: [98, 87, 92],
    origin: Point { x: 0, y: -1 },
    size: (640, 480),
    single: (7,),
    shapes: [Shape::Empty, Shape::Dot(Point { x: 1, y: 2 }), Shape::Line(Point { x: 1, y: 2 }, Point { x: 3, y: 4 }), Shape::Circle { center: Point { x: 5, y: 6 }, radius: 7 }],
    tags: map! { "a": 1, "b": None },
    empty_list: [],
    empty_map: map! {},
    unit: (),
}"#
    );

    let formatter = PrettyFormatter::new()
        .with_depth_limit(2)
        .with_use_trailing_comma(false);
    assert_eq!(
        pretty(formatter, &vec![vec![vec![1, 2], vec![3]], vec![]]),
        "[\n    [\n        [1, 2],\n        [3]\n    ],\n    []\n]"
    );

    let formatter = PrettyFormatter::new().with_depth_limit(0);
    assert_eq!(pretty(formatter, &vec![(1, 2)]), "[(1, 2)]");
}

#[test]
fn comments() {
    let point = Point { x: 1, y: 2 };

    let output = ser::pretty()
        .with_comments([
            (vec![], "The point"),
            (vec!["x"], "Horizontal position"),
            (vec!["y"], "Vertical position,\n\nmeasured from the top"),
        ])
        .to_string(&point)
        .unwrap();
    assert_eq!(
        output,
        "// The point
Point {
    // Horizontal position
    x: 1,
    // Vertical position,
    //
    // measured from the top
    y: 2,
}"
    );
    assert_eq!(from_str::<Point>(&output).unwrap(), point);

    let output = ser::compact()
        .with_comments([(vec![], "The point"), (vec!["y"], "Vertical */ /* position")])
        .to_string(&point)
        .unwrap();
    assert_eq!(output, "/* The point */Point{x:1,/* Vertical * / / * position */y:2}");
    assert_eq!(from_str::<Point>(&output).unwrap(), point);
}

#[test]
fn comments_in_containers() {
    let scene = scene();

    let mut serial = ser::pretty();
    serial.add_comments([
        (vec!["scores", "1"], "second score"),
        (vec!["shapes", "1", "0", "x"], "x of the dot"),
        (vec!["shapes", "2", "1"], "end of the line"),
        (vec!["tags", "\"b\""], "tag b"),
        (vec!["size"], "width and height"),
    ]);
    serial.add_vars([(vec!["origin"], "origin")]);
    let output = serial.to_string(&scene).unwrap();

    assert!(
        output.contains("    scores: [\n        98,\n        // second score\n        87,\n"),
        "{output}"
    );
    assert!(
        output.contains("            // x of the dot\n            x: 1,\n"),
        "{output}"
    );
    assert!(
        output.contains("            // end of the line\n            Point {\n"),
        "{output}"
    );
    assert!(output.contains("        // tag b\n        \"b\": None,\n"), "{output}");
    assert!(output.contains("    // width and height\n    size: (\n"), "{output}");
    assert!(output.contains("    origin,\n"), "{output}");

    let document = format!("let origin = Point {{ x: 0, y: -1 }};\n{output}");
    assert_eq!(from_str::<Scene>(&document).unwrap(), scene);

    let formatter = PrettyFormatter::new().with_compact_arrays(true);
    let output = ser::builder(formatter)
        .with_comments([(vec!["1"], "second")])
        .to_string(&vec![1, 2, 3])
        .unwrap();
    assert_eq!(output, "[1, /* second */ 2, 3]");
    assert_eq!(from_str::<Vec<u8>>(&output).unwrap(), [1, 2, 3]);

    let output = ser::pretty()
        .with_comments([(vec![], "Default point"), (vec!["x"], "unused after the call")])
        .to_string_var(&1, "x")
        .unwrap();
    assert_eq!(output, "// Default point\nlet x = 1;");

    let mut serial = ser::pretty().with_comments([(Vec::<&str>::new(), "once")]);
    assert_eq!(serial.to_string(&1).unwrap(), "// once\n1");
    assert_eq!(serial.to_string(&1).unwrap(), "1");
}
