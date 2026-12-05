use std::collections::HashMap;
use std::io;

use rson_rs::ser;
use serde_derive::Serialize;

#[derive(Serialize)]
struct Config {
    boolean: bool,
    float: f32,
    map: HashMap<u8, char>,
    nested: Nested,
}

#[derive(Serialize)]
struct Nested {
    a: String,
    b: char,
}

fn main() {
    let config = Config {
        boolean: false,
        float: 2.18,
        map: HashMap::from_iter(vec![(0, '1'), (1, '2'), (3, '5'), (8, '1')]),
        nested: Nested {
            a: "Hello from \"RSON\"".to_string(),
            b: 'b',
        },
    };

    ser::pretty()
        .to_writer(io::stdout(), &config)
        .expect("Serialization failed");
    println!();
}
