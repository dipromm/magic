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
