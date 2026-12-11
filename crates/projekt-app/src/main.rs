//! Entry point of Projekt v3: interface, `--info` and `--snapshot`.

fn main() {
    // First of all: the labels of the node registry are computed in the language of that moment.
    let args = match projekt_app::language::apply_at_startup(std::env::args().skip(1).collect()) {
        Ok(args) => args,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    std::process::exit(projekt_app::cli::launch(args));
}
