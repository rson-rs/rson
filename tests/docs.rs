use std::path::Path;

fn rson_blocks(file: &str) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    let text = std::fs::read_to_string(path).unwrap();

    let mut blocks = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        match &mut current {
            None if line == "```rust,ignore" => current = Some(String::new()),
            None => (),
            Some(block) if line == "```" => {
                blocks.push(std::mem::take(block));
                current = None;
            },
            Some(block) => {
                block.push_str(line);
                block.push('\n');
            },
        }
    }
    blocks
}

#[test]
fn readme_documents_are_valid() {
    let blocks = rson_blocks("README.md");
    assert!(!blocks.is_empty());

    for block in blocks {
        let value: serde_json::Value = rson_rs::from_str(&block).unwrap_or_else(|err| panic!("{err}\n{block}"));
        assert!(value.is_object(), "{block}");
    }
}

#[test]
fn readme_example() {
    let block = rson_blocks("README.md").remove(0);
    let value: serde_json::Value = rson_rs::from_str(&block).unwrap();

    assert_eq!(
        value,
        serde_json::json!({
            "materials": {
                "metal": { "reflectivity": 1.0 },
                "plastic": { "reflectivity": 0.5 },
            },
            "entities": [
                { "name": "hero", "material": "metal", "position": [0.0, 1.5] },
                { "name": "monster", "material": "plastic", "position": [4.0, -2.0] },
            ],
            "light": { "Point": { "intensity": 0.8, "color": { "Rgb": [255, 240, 200] } } },
            "fog": null,
        })
    );
}
