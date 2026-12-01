//! Entry point of Projekt v3: interface, `--info` and `--snapshot`.

fn main() {
    std::process::exit(projekt_app::cli::launch(std::env::args().skip(1).collect()));
}
