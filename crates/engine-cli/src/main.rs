use std::path::Path;

mod scenarios;

const SCHEMA_PATH: &str = "schema/card.schema.json";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("engine-cli {}", engine::version());
        return;
    }
    if args.first().map(String::as_str) == Some("schema") {
        let text = engine::schema::card_json_schema();
        if args.iter().any(|a| a == "--stdout") {
            print!("{text}");
            return;
        }
        // Ruta relativa a la raíz del repo (el workspace), no al directorio actual.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let path = root.join(SCHEMA_PATH);
        std::fs::create_dir_all(path.parent().unwrap()).expect("crear schema/");
        std::fs::write(&path, text).expect("escribir el esquema");
        println!("escrito {SCHEMA_PATH}");
        return;
    }
    if args.first().map(String::as_str) == Some("card") {
        std::process::exit(card_cmd(&args[1..]));
    }
    if args.first().map(String::as_str) == Some("registry") {
        std::process::exit(registry_cmd(&args[1..]));
    }
    if args.first().map(String::as_str) == Some("scenarios") {
        std::process::exit(scenarios::cmd(&args[1..]));
    }
    eprintln!(
        "uso: engine-cli --version | schema [--stdout] | card check <f>... | card diff <a> <b> | registry check [dir] | scenarios [ruta] [--json]"
    );
    std::process::exit(2);
}

fn load(path: &str) -> Result<engine::schema::Card, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    engine::schema::parse_card(&text).map_err(|e| format!("{path}: {e}"))
}

/// `card check <f>...` y `card diff <a> <b>`. Código 1 con errores o diferencias.
fn card_cmd(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("check") if args.len() > 1 => {
            let mut code = 0;
            for path in &args[1..] {
                match load(path) {
                    Err(e) => {
                        println!("{e}");
                        code = 1;
                    }
                    Ok(card) => {
                        for i in engine::schema::validate(&card) {
                            println!("{path}: {} {}: {}", i.level.as_str(), i.path, i.message);
                            if i.level == engine::schema::Level::Error {
                                code = 1;
                            }
                        }
                    }
                }
            }
            code
        }
        Some("diff") if args.len() == 3 => match (load(&args[1]), load(&args[2])) {
            (Ok(a), Ok(b)) => {
                let d = engine::schema::diff(&a, &b);
                for e in &d {
                    let show = |v: &Option<serde_json::Value>| {
                        v.as_ref().map_or("(falta)".to_string(), |v| v.to_string())
                    };
                    println!("{}: {} -> {}", e.path, show(&e.left), show(&e.right));
                }
                i32::from(!d.is_empty())
            }
            (a, b) => {
                for e in [a.err(), b.err()].into_iter().flatten() {
                    println!("{e}");
                }
                1
            }
        },
        _ => {
            eprintln!("uso: engine-cli card check <f>... | card diff <a> <b>");
            2
        }
    }
}

/// `registry check [dir]`: carga y valida las bibliotecas. Código 1 con errores.
/// Sin `dir` usa `registry` de la raíz del repo, fijada en compilación.
fn registry_cmd(args: &[String]) -> i32 {
    if args.first().map(String::as_str) != Some("check") || args.len() > 2 {
        eprintln!("uso: engine-cli registry check [dir]");
        return 2;
    }
    let dir = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| format!("{}/../../registry", env!("CARGO_MANIFEST_DIR")));
    match engine::registry::load(&dir) {
        Ok(r) => {
            println!(
                "registry ok: {} palabras clave, {} fichas, {} puntos de regla",
                r.keywords.len(),
                r.tokens.len(),
                r.rule_points.len()
            );
            0
        }
        Err(e) => {
            println!("{e}");
            1
        }
    }
}
