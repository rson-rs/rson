use std::collections::BTreeMap;
use std::fmt::Debug;

use rson_rs::ser::formatter::PrettyFormatter;
use rson_rs::{Options, RsonDeErrorKind, RsonSerError, from_str, ser, to_string_compact, to_string_pretty};
use serde::de::DeserializeOwned;
use serde_derive::{Deserialize, Serialize};
use serde_json::Value;

fn roundtrip<T: serde::Serialize + DeserializeOwned + PartialEq + Debug>(value: T) {
    let no_trailing_comma = PrettyFormatter::new().with_use_trailing_comma(false);
    let short_variants = PrettyFormatter::new().with_compact_structs(true);

    for serial in [
        to_string_compact(&value).unwrap(),
        to_string_pretty(&value).unwrap(),
        ser::builder(no_trailing_comma).to_string(&value).unwrap(),
        ser::builder(short_variants).to_string(&value).unwrap(),
    ] {
        let deserial: T = from_str(&serial).unwrap_or_else(|err| panic!("{err}\n{serial}"));
        assert_eq!(value, deserial, "{serial}");
    }
}

fn de_kind<T: DeserializeOwned + Debug>(input: &str) -> RsonDeErrorKind {
    from_str::<T>(input).unwrap_err().kind
}

fn nested_value(depth: usize) -> Value {
    let mut value = Value::from(1);
    for _ in 0..depth {
        value = Value::Array(vec![value]);
    }
    value
}

#[test]
fn deeply_nested_input_is_rejected() {
    for depth in [200, 10_000, 100_000] {
        for (open, close) in [
            ("[", "]"),
            ("(", ",)"),
            ("Some(", ")"),
            ("S { a: ", " }"),
            ("map!{ 1: ", " }"),
        ] {
            let input = format!("{}1{}", open.repeat(depth), close.repeat(depth));
            assert_eq!(
                de_kind::<Value>(&input),
                RsonDeErrorKind::ExceededRecursionLimit,
                "{open} x {depth}"
            );
        }
    }
}

#[test]
fn long_operator_chains_are_rejected() {
    for input in [
        format!("{}1", "-".repeat(10_000)),
        format!("{}x", "&".repeat(10_000)),
        format!("a{}", ".b".repeat(10_000)),
        format!("f{}", "()".repeat(10_000)),
        format!("1{}", " + 1".repeat(10_000)),
        format!("1{}", " as u8".repeat(10_000)),
        format!("{}1", "return ".repeat(10_000)),
        format!("x{}", "::<y".repeat(10_000)),
        format!("[1, 2, {}1]", "!".repeat(10_000)),
    ] {
        assert_eq!(
            de_kind::<Value>(&input),
            RsonDeErrorKind::ExceededRecursionLimit,
            "{}",
            &input[..20]
        );
    }
}

#[test]
fn deep_variable_chains_are_rejected() {
    let mut input = String::new();
    for index in 0..1000 {
        input.push_str(&format!("let v{index} = [v{}];\n", index + 1));
    }
    input.push_str("let v1000 = 1;\nv0");
    assert_eq!(de_kind::<Value>(&input), RsonDeErrorKind::ExceededRecursionLimit);

    let mut input = String::new();
    for index in 0..1000 {
        input.push_str(&format!("let v{index} = v{};\n", index + 1));
    }
    input.push_str("let v1000 = 1;\nv0");
    assert_eq!(de_kind::<u8>(&input), RsonDeErrorKind::ExceededRecursionLimit);
}

#[test]
fn wide_input_is_not_limited() {
    let list: Vec<i32> = (-5000..5000).collect();
    roundtrip(list);

    let map: BTreeMap<String, (i8, Option<bool>)> = (0..2000).map(|i| (format!("key{i}"), (-1, Some(true)))).collect();
    roundtrip(map);
}

#[test]
fn recursion_limit_is_configurable() {
    let input = "[[[[1]]]]";
    assert!(from_str::<Value>(input).is_ok());
    assert!(
        Options::default()
            .with_recursion_limit(4)
            .from_str::<Value>(input)
            .is_ok()
    );
    assert_eq!(
        Options::default()
            .with_recursion_limit(3)
            .from_str::<Value>(input)
            .unwrap_err()
            .kind,
        RsonDeErrorKind::ExceededRecursionLimit
    );

    let deep = format!("{}1{}", "[".repeat(200), "]".repeat(200));
    assert!(
        Options::default()
            .with_recursion_limit(300)
            .from_str::<Value>(&deep)
            .is_ok()
    );
    assert!(
        Options::default()
            .without_recursion_limit()
            .from_str::<Value>(input)
            .is_ok()
    );
}

#[test]
fn deeply_nested_value_is_not_serialized() {
    let value = nested_value(100);
    assert_eq!(to_string_compact(&value).unwrap().len(), 201);

    let value = nested_value(300);
    assert_eq!(to_string_compact(&value), Err(RsonSerError::ExceededRecursionLimit));
    assert_eq!(to_string_pretty(&value), Err(RsonSerError::ExceededRecursionLimit));
    assert_eq!(
        Options::default()
            .with_recursion_limit(400)
            .to_string_compact(&value)
            .unwrap()
            .len(),
        601
    );

    let options = Options::default().with_recursion_limit(3);
    assert!(options.to_string_compact(&Some((1, [2]))).is_ok());
    assert_eq!(
        options.to_string_compact(&Some((1, [[2]]))),
        Err(RsonSerError::ExceededRecursionLimit)
    );
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Keywords {
    #[serde(rename = "type")]
    ty: u8,
    r#match: u8,
    #[serde(rename = "None")]
    none: u8,
    #[serde(rename = "true")]
    yes: bool,
    plain: u8,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename = "struct")]
struct KeywordStruct(u8);

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename = "Some")]
struct SomeStruct(u8);

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename = "impl")]
enum KeywordEnum {
    #[serde(rename = "None")]
    Nothing,
    #[serde(rename = "Some")]
    Something(u8),
    #[serde(rename = "fn")]
    Function {
        r#in: u8,
    },
    #[serde(rename = "false")]
    No,
    Plain,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Юникод {
    поле: u8,
}

#[test]
fn keyword_identifiers_are_raw() {
    let keywords = Keywords {
        ty: 1,
        r#match: 2,
        none: 3,
        yes: true,
        plain: 4,
    };
    assert_eq!(
        to_string_compact(&keywords).unwrap(),
        "Keywords{r#type:1,r#match:2,r#None:3,r#true:true,plain:4}"
    );
    roundtrip(keywords);

    assert_eq!(to_string_compact(&KeywordStruct(1)).unwrap(), "r#struct(1)");
    roundtrip(KeywordStruct(1));
    roundtrip(SomeStruct(1));
    roundtrip(Some(SomeStruct(1)));
    roundtrip(Юникод { поле: 1 });

    assert_eq!(to_string_compact(&KeywordEnum::Nothing).unwrap(), "r#impl::r#None");
    roundtrip(vec![
        KeywordEnum::Nothing,
        KeywordEnum::Something(1),
        KeywordEnum::Function { r#in: 2 },
        KeywordEnum::No,
        KeywordEnum::Plain,
    ]);
    roundtrip(vec![
        None,
        Some(KeywordEnum::Nothing),
        Some(KeywordEnum::Something(1)),
        Some(KeywordEnum::No),
    ]);
    roundtrip(Some(Some(KeywordEnum::Nothing)));
}

#[test]
fn raw_identifiers_are_accepted() {
    assert_eq!(
        from_str::<Keywords>("Keywords { r#type: 1, r#match: 2, None: 3, r#true: false, r#plain: 4 }").unwrap(),
        Keywords {
            ty: 1,
            r#match: 2,
            none: 3,
            yes: false,
            plain: 4,
        }
    );
    assert_eq!(from_str::<KeywordEnum>("r#None").unwrap(), KeywordEnum::Nothing);
    assert_eq!(from_str::<KeywordEnum>("r#Plain").unwrap(), KeywordEnum::Plain);
    assert_eq!(
        from_str::<KeywordEnum>("r#fn { r#in: 1 }").unwrap(),
        KeywordEnum::Function { r#in: 1 }
    );
    assert_eq!(from_str::<Option<KeywordEnum>>("None").unwrap(), None);
    assert_eq!(
        from_str::<Option<KeywordEnum>>("r#None").unwrap(),
        Some(KeywordEnum::Nothing)
    );
    assert_eq!(
        from_str::<Option<SomeStruct>>("r#Some(1)").unwrap(),
        Some(SomeStruct(1))
    );
    assert_eq!(from_str::<Option<u8>>("Some(1)").unwrap(), Some(1));
}

#[test]
fn invalid_identifiers_are_rejected() {
    #[derive(Serialize)]
    struct Dashed {
        #[serde(rename = "my-field")]
        field: u8,
    }

    #[derive(Serialize)]
    struct Digit {
        #[serde(rename = "1st")]
        field: u8,
    }

    #[derive(Serialize)]
    #[serde(rename = "my struct")]
    struct Spaced {
        field: u8,
    }

    #[derive(Serialize)]
    #[serde(rename = "")]
    struct Empty;

    #[derive(Serialize)]
    enum Reserved {
        #[serde(rename = "self")]
        Me,
        #[serde(rename = "a::b")]
        Path(u8),
    }

    fn invalid(name: &str) -> Result<String, RsonSerError> {
        Err(RsonSerError::InvalidIdentifier(name.to_string()))
    }

    assert_eq!(to_string_compact(&Dashed { field: 1 }), invalid("my-field"));
    assert_eq!(to_string_pretty(&Digit { field: 1 }), invalid("1st"));
    assert_eq!(to_string_compact(&Spaced { field: 1 }), invalid("my struct"));
    assert_eq!(to_string_compact(&Empty), invalid(""));
    assert_eq!(to_string_compact(&Reserved::Me), invalid("self"));
    assert_eq!(to_string_compact(&Reserved::Path(1)), invalid("a::b"));
    assert_eq!(
        to_string_compact(&Dashed { field: 1 }).unwrap_err().to_string(),
        "Invalid identifier `my-field`"
    );
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
enum Inner {
    Unit,
    New(u8),
    Tuple(u8, String),
    Struct { a: u8, b: Option<u8> },
    Nested(Box<Inner>),
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Plain {
    a: u8,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
enum Untagged {
    Inner(Inner),
    Plain(Plain),
    Num(u8),
    Pair(u8, u8),
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind")]
enum Internal {
    Holder { inner: Inner, list: Vec<Inner> },
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "t", content = "c")]
enum Adjacent {
    Unit,
    New(Inner),
    Struct { inner: Inner },
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Flattened {
    id: u8,
    #[serde(flatten)]
    rest: BTreeMap<String, Inner>,
}

fn inners() -> Vec<Inner> {
    vec![
        Inner::Unit,
        Inner::New(1),
        Inner::Tuple(2, "two".to_string()),
        Inner::Struct { a: 3, b: None },
        Inner::Struct { a: 3, b: Some(4) },
        Inner::Nested(Box::new(Inner::Nested(Box::new(Inner::New(5))))),
    ]
}

#[test]
fn enums_inside_untagged_enum() {
    roundtrip(inners().into_iter().map(Untagged::Inner).collect::<Vec<_>>());
    roundtrip(vec![
        Untagged::Plain(Plain { a: 2 }),
        Untagged::Num(3),
        Untagged::Pair(4, 5),
    ]);

    assert_eq!(
        to_string_compact(&Untagged::Inner(Inner::New(1))).unwrap(),
        "Inner::New(1)"
    );
    assert_eq!(
        from_str::<Untagged>("Inner::New(1)").unwrap(),
        Untagged::Inner(Inner::New(1))
    );
    assert_eq!(from_str::<Untagged>("Wrapper(1)").unwrap(), Untagged::Num(1));
}

#[test]
fn enums_inside_tagged_enums_and_flatten() {
    roundtrip(Internal::Holder {
        inner: Inner::Tuple(1, "x".to_string()),
        list: inners(),
    });
    roundtrip(vec![
        Adjacent::Unit,
        Adjacent::New(Inner::New(1)),
        Adjacent::New(Inner::Struct { a: 1, b: Some(2) }),
        Adjacent::Struct { inner: Inner::Unit },
    ]);
    roundtrip(Flattened {
        id: 1,
        rest: inners()
            .into_iter()
            .enumerate()
            .map(|(index, inner)| (format!("k{index}"), inner))
            .collect(),
    });
}

#[test]
fn enum_variants_in_self_describing_value() {
    let value: Value = from_str(
        r#"[
            Inner::Unit,
            Inner::New(1),
            Inner::Tuple(2, "two"),
            Inner::Struct { a: 3, b: None },
            Plain { a: 4 },
            Wrapper(5),
        ]"#,
    )
    .unwrap();

    assert_eq!(
        value,
        serde_json::json!([
            "Unit",
            { "New": 1 },
            { "Tuple": [2, "two"] },
            { "Struct": { "a": 3, "b": null } },
            { "a": 4 },
            5,
        ])
    );
}
