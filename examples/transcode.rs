fn main() {
    let data = r#"
        let metal = "metal";
        let plastic = "plastic";

        Scene {
            materials: map!{ // this is a map
                metal: Material {
                    reflectivity: 1.0,
                },
                plastic: Material {
                    reflectivity: 0.5,
                },
            },
            entities: [ // this is an array
                Entity {
                    name: "hero",
                    material: metal,
                },
                Entity {
                    name: "monster",
                    material: plastic,
                },
            ],
        }
        "#;

    let value: serde_json::Value = rson_rs::from_str(data).expect("Failed to deserialize");
    let json = serde_json::to_string_pretty(&value).expect("Failed to serialize");
    println!("{json}");
}
