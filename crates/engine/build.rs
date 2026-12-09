//! Registro automático: un bloque es un fichero `src/blocks/<nombre>.rs` con una
//! estructura `<Nombre>` (en PascalCase; `if_block` → `If`) que implementa `Block`.

use std::{env, fs, path::Path};

fn pascal(f: &str) -> String {
    let f = f.strip_suffix("_block").unwrap_or(f);
    // `PT` va en mayúsculas en los nombres del esquema (`SetPT`, `ModifyPT`).
    let f = f.replace("_pt", "_PT");
    f.split('_')
        .map(|p| {
            let mut c = p.chars();
            c.next()
                .map(|h| h.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
        .collect()
}

fn main() {
    println!("cargo:rerun-if-changed=src/blocks");
    let mut nombres: Vec<String> = fs::read_dir("src/blocks")
        .unwrap()
        .filter_map(|e| {
            e.unwrap()
                .path()
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
        })
        .filter(|n| n != "mod")
        .collect();
    nombres.sort();
    nombres.dedup();
    let mut out = String::new();
    for n in &nombres {
        out += &format!(
            "#[path = \"{}/src/blocks/{n}.rs\"]\npub mod {n};\n",
            env::var("CARGO_MANIFEST_DIR").unwrap()
        );
    }
    out += "fn build_all() -> Vec<BlockMeta> {\n    vec![\n";
    for n in &nombres {
        out += &format!("        meta::<{n}::{}>(),\n", pascal(n));
    }
    out += "    ]\n}\n";
    let dest = Path::new(&env::var("OUT_DIR").unwrap()).join("blocks_registry.rs");
    fs::write(dest, out).unwrap();
}
