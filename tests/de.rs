use std::collections::HashMap;

use rson_rs::de::from_str;
use serde_derive::Deserialize;

#[derive(Debug, PartialEq, Deserialize)]
struct EmptyStruct1;

#[derive(Debug, PartialEq, Deserialize)]
struct EmptyStruct2 {}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
struct MyStruct {
    x: f32,
    y: f32,
}

#[derive(Debug, PartialEq, Deserialize)]
struct NewType(i32);

#[derive(Debug, PartialEq, Deserialize)]
struct TupleStruct(f32, f32);

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
enum MyEnum {
    A,
    B(bool),
    C(bool, f32),
    D { a: i32, b: i32 },
}

fn message<T: serde::de::DeserializeOwned + std::fmt::Debug>(input: &str) -> String {
    from_str::<T>(input).unwrap_err().to_string()
}

#[test]
fn empty_struct() {
    assert_eq!(from_str::<EmptyStruct1>("EmptyStruct1").unwrap(), EmptyStruct1);
    assert_eq!(from_str::<EmptyStruct2>("EmptyStruct2 {}").unwrap(), EmptyStruct2 {});
}

#[test]
fn structs() {
    let my_struct = MyStruct { x: 4.0, y: 7.0 };

    assert_eq!(from_str::<MyStruct>("MyStruct {x:4,y:7,}").unwrap(), my_struct);
    assert_eq!(from_str::<MyStruct>("MyStruct { y: 7.0, x: 4.0 }").unwrap(), my_struct);

    assert_eq!(from_str::<NewType>("NewType(42)").unwrap(), NewType(42));
    assert_eq!(from_str::<NewType>("NewType(-42,)").unwrap(), NewType(-42));

    assert_eq!(
        from_str::<TupleStruct>("TupleStruct(2,5,)").unwrap(),
        TupleStruct(2.0, 5.0)
    );
    assert_eq!(
        from_str::<TupleStruct>("TupleStruct(2.5, -5.0)").unwrap(),
        TupleStruct(2.5, -5.0)
    );
}

#[test]
fn struct_name_is_required() {
    assert!(from_str::<NewType>("(33)").is_err());
    assert!(from_str::<NewType>("Other(33)").is_err());
    assert!(from_str::<TupleStruct>("(3,4)").is_err());
    assert!(from_str::<TupleStruct>("TupleStruct(3)").is_err());
    assert!(from_str::<MyStruct>("Other { x: 4, y: 7 }").is_err());
}

#[test]
fn option() {
    assert_eq!(from_str::<Option<u8>>("Some(1)").unwrap(), Some(1));
    assert_eq!(from_str::<Option<u8>>("1").unwrap(), Some(1));
    assert_eq!(from_str::<Option<u8>>("None").unwrap(), None);
    assert_eq!(
        from_str::<Option<MyStruct>>("Some(MyStruct { x: 1, y: 2 })").unwrap(),
        Some(MyStruct { x: 1.0, y: 2.0 })
    );
}

#[test]
fn enums() {
    assert_eq!(from_str::<MyEnum>("A").unwrap(), MyEnum::A);
    assert_eq!(from_str::<MyEnum>("B(true,)").unwrap(), MyEnum::B(true));
    assert_eq!(from_str::<MyEnum>("C(true,3.5,)").unwrap(), MyEnum::C(true, 3.5));
    assert_eq!(from_str::<MyEnum>("D{a:2,b:3,}").unwrap(), MyEnum::D { a: 2, b: 3 });

    assert_eq!(from_str::<MyEnum>("MyEnum::A").unwrap(), MyEnum::A);
    assert_eq!(from_str::<MyEnum>("MyEnum::B(false)").unwrap(), MyEnum::B(false));
    assert_eq!(
        from_str::<MyEnum>("MyEnum::C(true, 3.5)").unwrap(),
        MyEnum::C(true, 3.5)
    );
    assert_eq!(from_str::<MyEnum>("MyEnum::D { a: 2, b: 3 }").unwrap(), MyEnum::D {
        a: 2,
        b: 3
    });
    assert_eq!(from_str::<MyEnum>("\"A\"").unwrap(), MyEnum::A);

    assert!(from_str::<MyEnum>("Other::A").is_err());
    assert!(from_str::<MyEnum>("E").is_err());
    assert!(from_str::<MyEnum>("B").is_err());
    assert!(from_str::<MyEnum>("A(true)").is_err());
    assert!(from_str::<MyEnum>("C(true)").is_err());
    assert!(from_str::<MyEnum>("D(1, 2)").is_err());
}

#[test]
fn arrays() {
    assert_eq!(from_str::<[i32; 0]>("()").unwrap(), []);
    assert_eq!(from_str::<Vec<i32>>("[]").unwrap(), Vec::<i32>::new());

    assert_eq!(from_str::<[i32; 3]>("(2,3,4,)").unwrap(), [2, 3, 4]);
    assert_eq!(from_str::<Vec<i32>>("[2,3,4,]").unwrap(), [2, 3, 4]);
    assert_eq!(from_str::<Vec<Vec<u8>>>("[[1], [], [2, 3]]").unwrap(), [
        vec![1],
        vec![],
        vec![2, 3]
    ]);
}

#[test]
fn map() {
    let map = HashMap::from([((true, false), 4), ((false, false), 123)]);

    assert_eq!(
        from_str::<HashMap<(bool, bool), i32>>(
            "map!{
        (true,false,):4,
        (false,false,):123,
    }"
        )
        .unwrap(),
        map
    );
    assert_eq!(
        from_str::<HashMap<(bool, bool), i32>>("[((true, false), 4), ((false, false), 123)]").unwrap(),
        map
    );
    assert_eq!(
        from_str::<HashMap<String, MyEnum>>(r#"map!{ "a": A, "b": MyEnum::B(true) }"#).unwrap(),
        HashMap::from([("a".to_string(), MyEnum::A), ("b".to_string(), MyEnum::B(true))])
    );
}

#[test]
fn strings() {
    assert_eq!(from_str::<String>("\"String\"").unwrap(), "String");
    assert_eq!(from_str::<String>(r###"r##"String"##"###).unwrap(), "String");
    assert_eq!(from_str::<String>(r#""\"Quoted\"""#).unwrap(), "\"Quoted\"");
    assert_eq!(from_str::<String>(r#""tab\t\u{444}\n""#).unwrap(), "tab\t\u{444}\n");
    assert_eq!(from_str::<String>("\"multi\nline\"").unwrap(), "multi\nline");
}

#[test]
fn chars() {
    assert_eq!(from_str::<char>("'c'").unwrap(), 'c');
    assert_eq!(from_str::<char>("'\\''").unwrap(), '\'');
    assert_eq!(from_str::<char>("'\\n'").unwrap(), '\n');
}

#[test]
fn numbers() {
    assert_eq!(from_str::<u32>("1_000").unwrap(), 1000);
    assert_eq!(from_str::<u8>("0b101").unwrap(), 5);
    assert_eq!(from_str::<i16>("-0o17").unwrap(), -15);
    assert_eq!(from_str::<u8>("5u8").unwrap(), 5);
    assert_eq!(from_str::<f64>("1e3").unwrap(), 1000.0);
    assert_eq!(from_str::<f32>("2.5f32").unwrap(), 2.5);
    assert!(from_str::<bool>("true").unwrap());
}

#[test]
fn comments() {
    assert_eq!(
        from_str::<MyStruct>(
            "// Leading comment
MyStruct {
x: 1.0, // x is just 1
// There is another comment in the very next line..
// And y is indeed
/* This is block comment */y: 2.0 // 2!
/*
 * This is multiline block comment / z: 3.0
 * with another block comment /*inside*/
 */
    }/* tail */"
        )
        .unwrap(),
        MyStruct { x: 1.0, y: 2.0 }
    );
}

#[test]
fn whitespace() {
    assert_eq!(
        from_str::<MyStruct>("\nMyStruct  \t { \n x   : 3.5 , \t y\n: 4.5 \n } \t\n").unwrap(),
        MyStruct { x: 3.5, y: 4.5 }
    );
}

#[test]
fn wrong_value() {
    assert_eq!(message::<f32>("'c'"), "1:1: Expected f32, found `'c'`");
    assert_eq!(message::<String>("'c'"), "1:1: Expected string, found `'c'`");
    assert_eq!(message::<HashMap<u32, u32>>("'c'"), "1:1: Expected map, found `'c'`");
    assert_eq!(
        message::<[u8; 5]>("'c'"),
        "1:1: Expected tuple of 5 elements, found `'c'`"
    );
    assert_eq!(message::<Vec<u32>>("'c'"), "1:1: Expected array, found `'c'`");
    assert_eq!(message::<MyEnum>("'c'"), "1:1: Expected enum `MyEnum`, found `'c'`");
    assert_eq!(
        message::<MyStruct>("'c'"),
        "1:1: Expected struct `MyStruct`, found `'c'`"
    );
    assert_eq!(
        message::<(u8, bool)>("'c'"),
        "1:1: Expected tuple of 2 elements, found `'c'`"
    );
    assert_eq!(message::<bool>("notabool"), "1:1: Unknown variable `notabool`");

    assert_eq!(
        message::<MyStruct>("MyStruct{\n    x: true}"),
        "2:8: Expected f32, found `true`"
    );
    assert!(message::<MyStruct>("MyStruct{\n    x: 3.5, \n    y:}").starts_with("3:7: "));
}

#[test]
fn untagged() {
    #[derive(Deserialize, Debug, PartialEq)]
    #[serde(untagged)]
    enum Untagged {
        U8(u8),
        Bool(bool),
    }

    assert_eq!(from_str::<Untagged>("true").unwrap(), Untagged::Bool(true));
    assert_eq!(from_str::<Untagged>("7").unwrap(), Untagged::U8(7));
}

#[test]
fn unknown_and_ignored_fields() {
    #[derive(Deserialize, Debug, PartialEq)]
    #[serde(deny_unknown_fields)]
    struct Strict {
        a: u8,
    }

    #[derive(Deserialize, Debug, PartialEq)]
    struct Lenient {
        a: u8,
        #[serde(default)]
        b: Option<u8>,
    }

    assert_eq!(
        message::<Strict>("Strict { a: 1, c: 2 }"),
        "1:16: Unknown field `c` in struct `Strict`, expected `a`"
    );
    assert_eq!(
        from_str::<Lenient>("Lenient { a: 1, c: Whatever { x: [1, 2] } }").unwrap(),
        Lenient { a: 1, b: None }
    );
}
