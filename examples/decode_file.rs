use std::collections::HashMap;
use std::fs::File;
use std::process::ExitCode;

use rson_rs::old::de::from_reader;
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
    let file = File::open(&input_path).expect("Failed opening file");

    match from_reader::<_, Config>(file) {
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
