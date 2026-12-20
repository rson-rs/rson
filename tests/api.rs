use std::fmt;
use std::io::{self, Read};
use std::marker::PhantomData;

use rson_rs::{
    Options, Position, RsonDeError, RsonDeErrorKind, RsonSerError, Span, de, from_bytes, from_reader, from_str,
    from_str_seed, ser, to_string_compact, to_string_pretty, to_writer_compact, to_writer_pretty,
};
use serde::de::{DeserializeSeed, Deserializer, SeqAccess, Visitor};
use serde_derive::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
struct Point {
    x: i32,
    y: i32,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
enum Color {
    Red,
    Rgb(u8, u8, u8),
}

struct FailingReader;

impl Read for FailingReader {
    fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("broken reader"))
    }
}

struct ExtendVec<'a>(&'a mut Vec<i32>);

impl<'de> DeserializeSeed<'de> for ExtendVec<'_> {
    type Value = usize;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<usize, D::Error> {
        struct ExtendVisitor<'a>(&'a mut Vec<i32>);

        impl<'de> Visitor<'de> for ExtendVisitor<'_> {
            type Value = usize;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an array of integers")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<usize, A::Error> {
                let mut count = 0;
                while let Some(item) = seq.next_element()? {
                    self.0.push(item);
                    count += 1;
                }
                Ok(count)
            }
        }

        deserializer.deserialize_seq(ExtendVisitor(self.0))
    }
}

#[test]
fn from_bytes_and_reader() {
    let point = Point { x: 1, y: -2 };
    let input = "Point { x: 1, y: -2 }";

    assert_eq!(from_bytes::<Point>(input.as_bytes()).unwrap(), point);
    assert_eq!(from_reader::<_, Point>(input.as_bytes()).unwrap(), point);
    assert_eq!(from_reader::<_, Point>(io::Cursor::new(input)).unwrap(), point);

    let err = from_bytes::<Point>(b"Point { x: 1, y: \xff }").unwrap_err();
    assert!(matches!(err.kind, RsonDeErrorKind::Utf8(_)), "{err:?}");
    assert_eq!(err.span, None);

    let err = from_reader::<_, Point>(FailingReader).unwrap_err();
    assert_eq!(err.kind, RsonDeErrorKind::Io("broken reader".to_string()));
    assert_eq!(err.to_string(), "IO error: broken reader");
}

#[test]
fn deserialize_with_seed() {
    let mut items = vec![1];
    assert_eq!(from_str_seed("[2, 3]", ExtendVec(&mut items)).unwrap(), 2);
    assert_eq!(items, [1, 2, 3]);

    let deserial = de::builder().from_str("let more = [4]; [5, 6, 7]").unwrap();
    assert_eq!(deserial.deserialize_seed(ExtendVec(&mut items)).unwrap(), 3);
    assert_eq!(items, [1, 2, 3, 5, 6, 7]);

    assert_eq!(
        from_str_seed("Point { x: 1, y: 2 }", PhantomData::<Point>).unwrap(),
        Point { x: 1, y: 2 }
    );

    let err = from_str_seed("[1, true]", ExtendVec(&mut items)).unwrap_err();
    assert_eq!(err.to_string(), "1:5: Expected i32, found `true`");
}

#[test]
fn writers() {
    let point = Point { x: 1, y: -2 };

    let mut buf = Vec::new();
    to_writer_compact(&mut buf, &point).unwrap();
    assert_eq!(buf, b"Point{x:1,y:-2}");

    let mut buf = Vec::new();
    to_writer_pretty(&mut buf, &point).unwrap();
    assert_eq!(buf, b"Point {\n    x: 1,\n    y: -2,\n}");
}

#[test]
fn options_roundtrip() {
    let options = Options::new().with_recursion_limit(16);
    let point = Point { x: 1, y: -2 };

    let compact = options.to_string_compact(&point).unwrap();
    let pretty = options.to_string_pretty(&point).unwrap();
    assert_eq!(compact, to_string_compact(&point).unwrap());
    assert_eq!(pretty, to_string_pretty(&point).unwrap());

    assert_eq!(options.from_str::<Point>(&compact).unwrap(), point);
    assert_eq!(options.from_bytes::<Point>(pretty.as_bytes()).unwrap(), point);
    assert_eq!(options.from_reader::<_, Point>(pretty.as_bytes()).unwrap(), point);

    let mut buf = Vec::new();
    options.to_writer_compact(&mut buf, &point).unwrap();
    assert_eq!(buf, compact.as_bytes());

    let mut buf = Vec::new();
    options.to_writer_pretty(&mut buf, &point).unwrap();
    assert_eq!(buf, pretty.as_bytes());

    assert_eq!(Options::default().recursion_limit, Some(128));
    assert_eq!(Options::new().without_recursion_limit().recursion_limit, None);

    let deserial = de::builder().with_options(options.clone()).from_str(&compact).unwrap();
    assert_eq!(deserial.deserialize::<Point>().unwrap(), point);
    assert_eq!(ser::compact().with_options(options).to_string(&point).unwrap(), compact);
}

#[test]
fn error_span() {
    let err = from_str::<Vec<Point>>("[\n    Point { x: 1, y: 2 },\n    Point { x: true, y: 2 },\n]").unwrap_err();
    assert_eq!(err, RsonDeError {
        kind: RsonDeErrorKind::UnexpectedExpr {
            expected: "i32".to_string(),
            found: "true".to_string(),
        },
        span: Some(Span {
            start: Position { line: 3, column: 16 },
            end: Position { line: 3, column: 20 },
        }),
        module: Some(Box::default()),
    });
    assert_eq!(err.position(), Some(Position { line: 3, column: 16 }));
    assert_eq!(err.span.unwrap().to_string(), "3:16-3:20");
    assert_eq!(err.clone(), err);

    let err = from_str::<Point>("Point {\n    x: 1,\n    y: [\n        3,\n    ],\n}").unwrap_err();
    assert_eq!(
        err.span,
        Some(Span {
            start: Position { line: 3, column: 8 },
            end: Position { line: 5, column: 6 },
        })
    );
}

#[test]
fn serde_error_kinds() {
    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    struct Strict {
        a: u8,
        b: u8,
        c: u8,
    }

    let kind = |input: &str| from_str::<Strict>(input).unwrap_err().kind;

    assert_eq!(kind("Strict { a: 1, b: 2 }"), RsonDeErrorKind::MissingField {
        field: "c",
        outer: Some("Strict".to_string()),
    });
    assert_eq!(
        kind("Strict { a: 1, b: 2, c: 3, a: 4 }"),
        RsonDeErrorKind::DuplicateField {
            field: "a",
            outer: Some("Strict".to_string()),
        }
    );

    let err = from_str::<Strict>("Strict { a: 1, b: 2, c: 3, d: 4 }").unwrap_err();
    assert_eq!(err.kind, RsonDeErrorKind::UnknownField {
        found: "d".to_string(),
        expected: &["a", "b", "c"],
        outer: Some("Strict".to_string()),
    });
    assert_eq!(
        err.to_string(),
        "1:28: Unknown field `d` in struct `Strict`, expected one of `a`, `b`, `c`"
    );

    let err = from_str::<Color>("Color::Blue").unwrap_err();
    assert_eq!(err.kind, RsonDeErrorKind::UnknownVariant {
        found: "Blue".to_string(),
        expected: &["Red", "Rgb"],
        outer: Some("Color".to_string()),
    });

    let err = from_str::<Vec<Vec<Strict>>>("[[Strict { a: 1, b: 2, c: 3 }, Strict { a: 1 }]]").unwrap_err();
    assert_eq!(err.to_string(), "1:32: Missing field `b` in struct `Strict`");

    let err = from_str::<[u8; 2]>("[1]").unwrap_err();
    assert_eq!(err.to_string(), "1:1: Expected tuple of 2 elements, found `[1]`");

    let err = from_str::<std::num::NonZeroU8>("0").unwrap_err();
    assert!(matches!(err.kind, RsonDeErrorKind::Message(_)), "{err:?}");
    assert_eq!(err.position(), Some(Position { line: 1, column: 1 }));
}

#[test]
fn ser_error_is_comparable() {
    #[derive(Serialize)]
    struct Invalid {
        #[serde(rename = "a b")]
        field: u8,
    }

    let err = to_string_compact(&Invalid { field: 1 }).unwrap_err();
    assert_eq!(err, RsonSerError::InvalidIdentifier("a b".to_string()));
    assert_eq!(err.clone(), err);

    struct FailingWriter;

    impl io::Write for FailingWriter {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("broken writer"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    assert_eq!(
        to_writer_compact(FailingWriter, &1u8),
        Err(RsonSerError::Io("broken writer".to_string()))
    );
}
