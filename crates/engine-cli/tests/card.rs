use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_engine-cli"))
        .args(args)
        .output()
        .unwrap()
}

fn ex(dir: &str) -> String {
    format!(
        "{}/../engine/tests/{dir}/rabid_gnaw.json",
        env!("CARGO_MANIFEST_DIR")
    )
}

#[test]
fn check_example_ok_and_variant_fails() {
    assert_eq!(
        run(&["card", "check", &ex("examples")]).status.code(),
        Some(0)
    );
    assert_eq!(
        run(&["card", "check", &ex("variants")]).status.code(),
        Some(1)
    );
}

#[test]
fn diff_example_variant_and_self() {
    let out = run(&["card", "diff", &ex("examples"), &ex("variants")]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stdout).contains("faces[0].abilities[0].targets[0]"));
    assert_eq!(
        run(&["card", "diff", &ex("examples"), &ex("examples")])
            .status
            .code(),
        Some(0)
    );
}
