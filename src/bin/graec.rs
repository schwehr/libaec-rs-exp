fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    if let Err(err) = libaec_rs::cli::run_cli(&refs) {
        eprintln!("{err}");
        std::process::exit(1);
    }
}
