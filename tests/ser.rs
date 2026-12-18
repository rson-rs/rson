use std::collections::BTreeMap;

use rson_rs::ser::formatter::PrettyFormatter;
use rson_rs::ser::{self, RsonSerializer, to_string_compact, to_string_pretty};
use serde::Serialize as _;
use serde_derive::Serialize;

#[derive(Serialize)]
struct EmptyStruct1;

#[derive(Serialize)]
struct EmptyStruct2 {}

#[derive(Serialize)]
struct MyStruct {
    x: f32,
    y: f32,
}

#[derive(Serialize)]
struct NewType(i32);

#[derive(Serialize)]
struct TupleStruct(f32, f32);

#[derive(Serialize)]
enum MyEnum {
    A,
    B(bool),
    C(bool, f32),
    D { a: i32, b: i32 },
}

#[derive(Serialize)]
struct Nested {
    list: Vec<Option<u8>>,
    inner: MyStruct,
    variant: MyEnum,
    empty: Vec<u8>,
}

fn nested() -> Nested {
    Nested {
        list: vec![Some(1), None],
        inner: MyStruct { x: 1.0, y: 2.5 },
        variant: MyEnum::B(true),
        empty: vec![],
    }
}

#[test]
fn empty_struct() {
    assert_eq!(to_string_compact(&EmptyStruct1).unwrap(), "EmptyStruct1");
    assert_eq!(to_string_compact(&EmptyStruct2 {}).unwrap(), "EmptyStruct2{}");

    assert_eq!(to_string_pretty(&EmptyStruct1).unwrap(), "EmptyStruct1");
    assert_eq!(to_string_pretty(&EmptyStruct2 {}).unwrap(), "EmptyStruct2 {}");
}

#[test]
fn structs() {
    let my_struct = MyStruct { x: 4.0, y: 7.0 };

    assert_eq!(to_string_compact(&my_struct).unwrap(), "MyStruct{x:4.0,y:7.0}");
    assert_eq!(to_string_compact(&NewType(42)).unwrap(), "NewType(42)");
    assert_eq!(
        to_string_compact(&TupleStruct(2.0, 5.0)).unwrap(),
        "TupleStruct(2.0,5.0)"
    );

    assert_eq!(
        to_string_pretty(&my_struct).unwrap(),
        "MyStruct {\n    x: 4.0,\n    y: 7.0,\n}"
    );
    assert_eq!(to_string_pretty(&NewType(42)).unwrap(), "NewType(42)");
    assert_eq!(
        to_string_pretty(&TupleStruct(2.0, 5.0)).unwrap(),
        "TupleStruct(\n    2.0,\n    5.0,\n)"
    );
}

#[test]
fn option() {
    assert_eq!(to_string_compact(&Some(1u8)).unwrap(), "1");
    assert_eq!(to_string_compact(&None::<u8>).unwrap(), "None");
    assert_eq!(to_string_pretty(&Some(1u8)).unwrap(), "1");

    let explicit = PrettyFormatter::new().with_explicit_some(true);
    assert_eq!(ser::builder(explicit).to_string(&Some(1u8)).unwrap(), "Some(1)");
    assert_eq!(ser::builder(explicit).to_string(&None::<u8>).unwrap(), "None");
}

#[test]
fn enums() {
    assert_eq!(to_string_compact(&MyEnum::A).unwrap(), "MyEnum::A");
    assert_eq!(to_string_compact(&MyEnum::B(true)).unwrap(), "MyEnum::B(true)");
    assert_eq!(to_string_compact(&MyEnum::C(true, 3.5)).unwrap(), "MyEnum::C(true,3.5)");
    assert_eq!(
        to_string_compact(&MyEnum::D { a: 2, b: 3 }).unwrap(),
        "MyEnum::D{a:2,b:3}"
    );

    assert_eq!(to_string_pretty(&MyEnum::A).unwrap(), "MyEnum::A");
    assert_eq!(to_string_pretty(&MyEnum::B(true)).unwrap(), "MyEnum::B(true)");
    assert_eq!(
        to_string_pretty(&MyEnum::C(true, 3.5)).unwrap(),
        "MyEnum::C(\n    true,\n    3.5,\n)"
    );
    assert_eq!(
        to_string_pretty(&MyEnum::D { a: 2, b: 3 }).unwrap(),
        "MyEnum::D {\n    a: 2,\n    b: 3,\n}"
    );

    let short = PrettyFormatter::new().with_full_enum_variant_name(false);
    assert_eq!(ser::builder(short).to_string(&MyEnum::A).unwrap(), "A");
    assert_eq!(
        ser::builder(short).to_string(&MyEnum::D { a: 2, b: 3 }).unwrap(),
        "D {\n    a: 2,\n    b: 3,\n}"
    );
}

#[test]
fn arrays() {
    let empty: [i32; 0] = [];
    assert_eq!(to_string_compact(&empty).unwrap(), "()");
    assert_eq!(to_string_compact(&(&empty as &[i32])).unwrap(), "[]");

    assert_eq!(to_string_compact(&[2, 3, 4i32]).unwrap(), "(2,3,4)");
    assert_eq!(to_string_compact(&(&[2, 3, 4i32] as &[i32])).unwrap(), "[2,3,4]");

    assert_eq!(to_string_pretty(&empty).unwrap(), "()");
    assert_eq!(to_string_pretty(&(&empty as &[i32])).unwrap(), "[]");
    assert_eq!(to_string_pretty(&vec![2, 3i32]).unwrap(), "[\n    2,\n    3,\n]");
}

#[test]
fn map() {
    let map = BTreeMap::from([((false, false), 123), ((true, false), 4)]);
    assert_eq!(
        to_string_compact(&map).unwrap(),
        "map!{(false,false):123,(true,false):4}"
    );

    let map = BTreeMap::from([(1u8, 'a'), (2, 'b')]);
    assert_eq!(to_string_pretty(&map).unwrap(), "map! {\n    1: 'a',\n    2: 'b',\n}");
    assert_eq!(to_string_pretty(&BTreeMap::<u8, u8>::new()).unwrap(), "map! {}");
}

#[test]
fn strings_and_chars() {
    assert_eq!(to_string_compact(&"Some string").unwrap(), "\"Some string\"");
    assert_eq!(to_string_compact(&r#""Quoted""#).unwrap(), r#""\"Quoted\"""#);
    assert_eq!(to_string_compact(&"tab\t\n\\").unwrap(), r#""tab\t\n\\""#);
    assert_eq!(to_string_compact(&'c').unwrap(), "'c'");
    assert_eq!(to_string_compact(&'\'').unwrap(), r"'\''");
}

#[test]
fn primitives() {
    assert_eq!(to_string_compact(&true).unwrap(), "true");
    assert_eq!(to_string_compact(&-5i8).unwrap(), "-5");
    assert_eq!(to_string_compact(&u64::MAX).unwrap(), "18446744073709551615");
    assert_eq!(to_string_compact(&1.0f32).unwrap(), "1.0");
    assert_eq!(to_string_compact(&-0.25f64).unwrap(), "-0.25");
    assert_eq!(to_string_compact(&()).unwrap(), "()");
    assert_eq!(to_string_compact(&(1u8, "a")).unwrap(), "(1,\"a\")");
}

#[test]
fn nested_compact() {
    assert_eq!(
        to_string_compact(&nested()).unwrap(),
        "Nested{list:[1,None],inner:MyStruct{x:1.0,y:2.5},variant:MyEnum::B(true),empty:[]}"
    );
}

#[test]
fn nested_pretty() {
    assert_eq!(
        to_string_pretty(&nested()).unwrap(),
        "Nested {
    list: [
        1,
        None,
    ],
    inner: MyStruct {
        x: 1.0,
        y: 2.5,
    },
    variant: MyEnum::B(true),
    empty: [],
}"
    );
}

#[test]
fn pretty_formatter_options() {
    let formatter = PrettyFormatter::with_indent(b"\t")
        .with_use_trailing_comma(false)
        .with_explicit_some(true)
        .with_full_enum_variant_name(false);

    assert_eq!(
        ser::builder(formatter).to_string(&nested()).unwrap(),
        "Nested {
\tlist: [
\t\tSome(1),
\t\tNone
\t],
\tinner: MyStruct {
\t\tx: 1.0,
\t\ty: 2.5
\t},
\tvariant: B(true),
\tempty: []
}"
    );
}

#[test]
fn writer() {
    let mut buf = Vec::new();
    ser::compact()
        .to_writer(&mut buf, &MyStruct { x: 1.0, y: 2.0 })
        .unwrap();
    assert_eq!(buf, b"MyStruct{x:1.0,y:2.0}");

    let mut serializer = RsonSerializer::new(Vec::new());
    MyEnum::A.serialize(&mut serializer).unwrap();
    assert_eq!(serializer.into_inner(), b"MyEnum::A");

    let mut serializer = RsonSerializer::pretty(Vec::new());
    vec![1u8].serialize(&mut serializer).unwrap();
    assert_eq!(serializer.into_inner(), b"[\n    1,\n]");
}
