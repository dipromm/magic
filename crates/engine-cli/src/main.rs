fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("engine-cli {}", engine::version());
        return;
    }
    eprintln!("uso: engine-cli --version");
    std::process::exit(2);
}
