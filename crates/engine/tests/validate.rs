use engine::schema::{parse_card, validate, Level};
use serde_json::Value;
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

fn path(dir: &str, name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(dir)
        .join(format!("{name}.json"))
}

fn issues(v: &Value) -> Vec<(Level, String)> {
    let card = parse_card(&v.to_string()).unwrap();
    validate(&card)
        .into_iter()
        .map(|i| (i.level, i.path))
        .collect()
}

fn rabid() -> Value {
    serde_json::from_str(&fs::read_to_string(path("examples", "rabid_gnaw")).unwrap()).unwrap()
}

const EFF0: &str = "faces[0].abilities[0].effects[0]";

#[test]
fn examples_have_no_issues() {
    for n in NAMES {
        let c = parse_card(&fs::read_to_string(path("examples", n)).unwrap()).unwrap();
        assert!(validate(&c).is_empty(), "{n}: {:?}", validate(&c));
    }
}

#[test]
fn missing_target_is_error_with_path() {
    let mut v = rabid();
    v["faces"][0]["abilities"][0]["effects"][0]["target"] = "target.5".into();
    let got = issues(&v);
    assert!(
        got.contains(&(Level::Error, format!("{EFF0}.target"))),
        "{got:?}"
    );
}

#[test]
fn event_object_in_spell_is_error() {
    let mut v = rabid();
    v["faces"][0]["abilities"][0]["effects"][0]["target"] = "event.object".into();
    assert!(issues(&v).contains(&(Level::Error, format!("{EFF0}.target"))));
}

#[test]
fn it_in_first_effect_is_error() {
    let mut v = rabid();
    v["faces"][0]["abilities"][0]["effects"][0]["target"] = "it".into();
    assert!(issues(&v).contains(&(Level::Error, format!("{EFF0}.target"))));
}

#[test]
fn unknown_ref_is_error() {
    let mut v = rabid();
    v["faces"][0]["abilities"][0]["effects"][0]["target"] = "foo".into();
    assert!(issues(&v).contains(&(Level::Error, format!("{EFF0}.target"))));
}

#[test]
fn unused_target_is_warning() {
    let mut v = rabid();
    let t = v["faces"][0]["abilities"][0]["targets"][0].clone();
    v["faces"][0]["abilities"][0]["targets"]
        .as_array_mut()
        .unwrap()
        .push(t);
    assert_eq!(
        issues(&v),
        vec![(
            Level::Warning,
            "faces[0].abilities[0].targets[2]".to_string()
        )]
    );
}

#[test]
fn non_canonical_card_is_error() {
    let c = parse_card(&fs::read_to_string(path("variants", "blossoming_sands")).unwrap()).unwrap();
    assert!(validate(&c).iter().any(|i| i.level == Level::Error));
}

fn matches_cond(target: &str) -> Value {
    serde_json::json!({"type": "Matches", "target": target, "filter": {"types": ["Creature"]}})
}

#[test]
fn event_ref_in_spell_condition_is_error_with_path() {
    let mut v = rabid();
    v["faces"][0]["abilities"][0]["effects"][0]["condition"] = matches_cond("event.object");
    let got = issues(&v);
    assert!(
        got.contains(&(Level::Error, format!("{EFF0}.condition.target"))),
        "{got:?}"
    );
}

#[test]
fn it_in_first_effect_condition_is_error_with_path() {
    let mut v = rabid();
    v["faces"][0]["abilities"][0]["effects"][0]["condition"] = matches_cond("it");
    assert!(issues(&v).contains(&(Level::Error, format!("{EFF0}.condition.target"))));
}

#[test]
fn event_ref_in_triggered_condition_is_valid() {
    let mut v: Value =
        serde_json::from_str(&fs::read_to_string(path("examples", "fecund_greenshell")).unwrap())
            .unwrap();
    let ab = &mut v["faces"][0]["abilities"][2];
    assert_eq!(ab["kind"], "triggered");
    ab["effects"][0]["condition"] = matches_cond("event.object");
    ab["triggers"][0]["condition"] = matches_cond("event.object");
    assert_eq!(issues(&v), vec![]);
}
