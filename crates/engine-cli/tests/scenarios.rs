use std::path::PathBuf;
use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_engine-cli"))
        .args(args)
        .output()
        .unwrap()
}

const VERDE: &str = "rule: \"504.1\"\nplayers: [alice, bob]\nsetup:\n  alice: {library: [Forest, Forest]}\nactions: []\nexpect_state:\n  alice: {library: 2}\n";
const ROJO: &str = "rule: \"504.1\"\nplayers: [alice, bob]\nsetup:\n  alice: {library: [Forest, Forest]}\nactions: []\nexpect_state:\n  alice: {library: 3}\n";
const PENDIENTE: &str = "rule: \"504.1\"\nplayers: [alice, bob]\npending: F3-5\nsetup: {}\nactions: []\nexpect_state:\n  alice: {library: 3}\n";

fn dir(nombre: &str, ficheros: &[(&str, &str)]) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "engine-cli-escenarios-{nombre}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for (n, t) in ficheros {
        std::fs::write(d.join(n), t).unwrap();
    }
    d
}

fn salida(o: &std::process::Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn informe_verdes_rojos_pendientes() {
    let d = dir(
        "trio",
        &[("a.yaml", VERDE), ("b.yaml", ROJO), ("c.yaml", PENDIENTE)],
    );
    let o = run(&["scenarios", d.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        salida(&o).contains("verdes: 1, rojos: 1, pendientes: 1"),
        "{}",
        salida(&o)
    );
    let d = dir("verde", &[("a.yaml", VERDE)]);
    assert_eq!(
        run(&["scenarios", d.to_str().unwrap()]).status.code(),
        Some(0)
    );
}

#[test]
fn rojo_no_soportado() {
    for (accion, texto) in [
        (
            "actions: [{player: alice, action: pass_priority}]",
            "pass_priority",
        ),
        (
            "start: {active_player: alice, step: Upkeep}\nactions: []",
            "start",
        ),
        ("actions: []\nexpect_state_extra: 1", "life"),
    ] {
        let extra = if texto == "life" {
            "setup:\n  alice: {life: 5}\n"
        } else {
            "setup: {}\n"
        };
        let yaml = format!(
            "rule: \"504.1\"\nplayers: [alice, bob]\n{extra}{}\nexpect_state:\n  alice: {{library: 0}}\n",
            accion.replace("\nexpect_state_extra: 1", "")
        );
        let d = dir(texto, &[("x.yaml", &yaml)]);
        let o = run(&["scenarios", d.to_str().unwrap()]);
        assert_eq!(o.status.code(), Some(1), "{texto}");
        assert!(
            salida(&o).contains(&format!("no soportado: {texto}")),
            "{texto}: {}",
            salida(&o)
        );
    }
}
