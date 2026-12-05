use std::collections::HashMap;
use std::process::ExitCode;

use rson_rs::from_str;
use serde_derive::Deserialize;

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct Config {
    boolean: bool,
    float: f32,
    map: HashMap<u8, char>,
    nested: Nested,
    tuple: (u32, u32),
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct Nested {
    a: String,
    b: char,
}

const CONFIG: &str = "Config {
    boolean: true,
    float: 8.2,
    map: map! {
        1: '1',
        2: '4',
        3: '9',
        4: '1',
        5: '2',
        6: '3',
    },
    nested: Nested{
        a: \"Decode me!\",
        b: 'z',
    },
    tuple: (3, 7),
}";

fn main() -> ExitCode {
    match from_str::<Config>(CONFIG) {
        Ok(config) => {
            println!("Config: {config:?}");
            ExitCode::SUCCESS
        },
        Err(err) => {
            println!("Failed to load config: {err}");
            ExitCode::FAILURE
        },
    }
}
