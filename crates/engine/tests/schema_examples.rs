use engine::schema::{parse_card, Card};
use std::fs;
use std::path::PathBuf;

const NAMES: [&str; 6] = [
    "rabid_gnaw",
    "blossoming_sands",
    "fecund_greenshell",
    "carrot_cake",
    "alanias_pathmaker",
    "stormcatch_mentor",
];

fn read(name: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/examples")
        .join(format!("{name}.json"));
    fs::read_to_string(p).unwrap()
}

#[test]
fn six_examples_parse() {
    for n in NAMES {
        let card: Card = parse_card(&read(n)).unwrap_or_else(|e| panic!("{n}: {e}"));
        assert!(!card.faces.is_empty(), "{n}");
    }
}

#[test]
fn roundtrip_is_identity() {
    for n in NAMES {
        let text = read(n);
        let card = parse_card(&text).unwrap();
        let back = serde_json::to_value(&card).unwrap();
        let orig: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(back, orig, "{n}");
    }
}

#[test]
fn unknown_field_reports_path() {
    let mut v: serde_json::Value = serde_json::from_str(&read("rabid_gnaw")).unwrap();
    v["faces"][0]["abilities"][0]["effects"][1]["foo"] = 1.into();
    let err = parse_card(&v.to_string()).unwrap_err();
    assert!(err.contains("faces[0].abilities[0].effects[1]"), "{err}");
    assert!(err.contains("foo"), "{err}");
}

#[test]
fn unknown_block_fails() {
    let mut v: serde_json::Value = serde_json::from_str(&read("rabid_gnaw")).unwrap();
    v["faces"][0]["abilities"][0]["effects"][0]["do"] = "Inventado".into();
    let err = parse_card(&v.to_string()).unwrap_err();
    assert!(err.contains("faces[0].abilities[0].effects[0]"), "{err}");
    assert!(err.contains("Inventado"), "{err}");
}

#[test]
fn schema_versionado_al_dia() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schema/card.schema.json");
    let on_disk = fs::read_to_string(path).unwrap();
    assert!(
        engine::schema::card_json_schema() == on_disk,
        "schema/card.schema.json desactualizado: ejecuta `cargo run -p engine-cli -- schema`"
    );
}
