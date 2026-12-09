use engine::registry::{self, RulePoint};
use engine::schema::{validate, Keyword, Level};

fn repo() -> String {
    format!("{}/../../registry", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn registry_loads_repo_libraries() {
    let r = registry::load(&repo()).unwrap();
    assert_eq!(r.keywords.len(), 10);
    assert_eq!(r.tokens.len(), 2);
    assert_eq!(RulePoint::ALL.len(), 11);
}

#[test]
fn every_keyword_has_expansion() {
    let r = registry::load(&repo()).unwrap();
    for k in [
        Keyword::Flying,
        Keyword::Reach,
        Keyword::Haste,
        Keyword::Vigilance,
        Keyword::Trample,
        Keyword::FirstStrike,
        Keyword::Prowess,
        Keyword::Equip,
        Keyword::Enchant,
        Keyword::Offspring,
    ] {
        assert_eq!(
            r.keywords.iter().filter(|d| d.keyword == k).count(),
            1,
            "{k:?}"
        );
    }
}

#[test]
fn unknown_rule_point_fails() {
    let dir = format!("{}/tests/registry_bad", env!("CARGO_MANIFEST_DIR"));
    let e = registry::load(&dir).unwrap_err();
    assert!(e.contains("keywords.yaml:4"), "{e}");
    assert!(e.contains("Inventado"), "{e}");
}

#[test]
fn tokens_are_full_cards() {
    let r = registry::load(&repo()).unwrap();
    let rabbit = r.tokens.iter().find(|c| c.name == "Rabbit").unwrap();
    assert_eq!(rabbit.faces[0].power, Some(1));
    assert!(r.tokens.iter().any(|c| c.name == "Food"));
    for c in &r.tokens {
        assert!(validate(c).iter().all(|i| i.level != Level::Error));
    }
}

#[test]
fn rule_points_md_matches_enum() {
    let text = std::fs::read_to_string(format!("{}/rule_points.md", repo())).unwrap();
    let mut names = registry::rule_point_names(&text);
    names.sort();
    let mut want: Vec<String> = RulePoint::ALL.iter().map(|p| format!("{p:?}")).collect();
    want.sort();
    assert_eq!(names, want);
}

#[test]
fn duplicate_rule_point_fails() {
    let dir = std::env::temp_dir().join(format!("registry_dup_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["keywords.yaml", "tokens.yaml", "rule_points.md"] {
        std::fs::copy(format!("{}/{f}", repo()), dir.join(f)).unwrap();
    }
    let md = std::fs::read_to_string(dir.join("rule_points.md")).unwrap();
    std::fs::write(
        dir.join("rule_points.md"),
        format!("{md}- `CanBlock`: otra vez\n"),
    )
    .unwrap();
    let e = registry::load(dir.to_str().unwrap()).unwrap_err();
    std::fs::remove_dir_all(&dir).ok();
    assert!(e.contains("repetido") && e.contains("CanBlock"), "{e}");
}
