fn main() {
    if let Err(e) = mathesis_projection::run(std::env::args().skip(1).collect()) {
        eprintln!("mathesis-projection: {e}");
        std::process::exit(1);
    }
}
