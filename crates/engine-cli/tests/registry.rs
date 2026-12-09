use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_engine-cli"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn registry_check_ok_and_bad() {
    assert_eq!(run(&["registry", "check"]).status.code(), Some(0));
    let bad = format!(
        "{}/../engine/tests/registry_bad",
        env!("CARGO_MANIFEST_DIR")
    );
    let o = run(&["registry", "check", &bad]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stdout).contains("keywords.yaml:4"));
}
