//! Point d'entrée de Projekt v3 : interface, `--info` et `--snapshot`.

fn main() {
    std::process::exit(projekt_app::cli::lancer(std::env::args().skip(1).collect()));
}
