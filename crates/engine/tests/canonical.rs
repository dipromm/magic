use engine::schema::{canonicalize, diff, parse_card, Card};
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
const VARIANTS: [&str; 3] = ["rabid_gnaw", "fecund_greenshell", "blossoming_sands"];

fn read(dir: &str, name: &str) -> Card {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(dir)
        .join(format!("{name}.json"));
    parse_card(&fs::read_to_string(p).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn examples_are_canonical() {
    for n in NAMES {
        let c = read("examples", n);
        assert_eq!(canonicalize(&c), c, "{n}");
    }
}

#[test]
fn variants_equal_after_canonicalize() {
    for n in VARIANTS {
        let (ex, var) = (read("examples", n), read("variants", n));
        assert_ne!(var, ex, "{n}: la variante debe diferir en bruto");
        assert_eq!(canonicalize(&var), ex, "{n}");
    }
}

#[test]
fn canonicalize_is_idempotent() {
    for n in VARIANTS {
        let once = canonicalize(&read("variants", n));
        assert_eq!(canonicalize(&once), once, "{n}");
    }
}

#[test]
fn diff_reports_paths() {
    let c = read("examples", "rabid_gnaw");
    assert!(diff(&c, &c).is_empty());
    let mut d = c.clone();
    if let engine::schema::Ability::Spell { effects, .. } = &mut d.faces[0].abilities[0] {
        if let engine::schema::Effect::ModifyPT { power, .. } = &mut effects[0] {
            *power = engine::schema::Amount::Fixed(3);
        }
    }
    let out = diff(&c, &d);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].path, "faces[0].abilities[0].effects[0].power");
    assert_eq!(out[0].left, Some(serde_json::json!(1)));
    assert_eq!(out[0].right, Some(serde_json::json!(3)));
}
