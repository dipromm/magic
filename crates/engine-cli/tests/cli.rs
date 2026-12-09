use std::process::Command;

#[test]
fn version_flag() {
    let out = Command::new(env!("CARGO_BIN_EXE_engine-cli"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "engine-cli 0.1.0"
    );
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_engine-cli"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn schema_is_deterministic() {
    assert_eq!(
        run(&["schema", "--stdout"]).stdout,
        run(&["schema", "--stdout"]).stdout
    );
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schema/card.schema.json");
    assert_eq!(
        run(&["schema", "--stdout"]).stdout,
        std::fs::read(path).unwrap()
    );
}
