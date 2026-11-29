fn main() {
    if let Err(error) = mathesis_catalog::operations::run(std::env::args().skip(1).collect()) {
        eprintln!("mathesis-ops: {error}");
        std::process::exit(1);
    }
}
