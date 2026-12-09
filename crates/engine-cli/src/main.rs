use std::path::Path;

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
    eprintln!("uso: engine-cli --version | schema [--stdout]");
    std::process::exit(2);
}
