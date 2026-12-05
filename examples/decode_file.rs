use std::collections::HashMap;
use std::fs;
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

fn main() -> ExitCode {
    let input_path = format!("{}/examples/example.rson", env!("CARGO_MANIFEST_DIR"));
    let input = fs::read_to_string(&input_path).expect("Failed reading file");

    match from_str::<Config>(&input) {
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
