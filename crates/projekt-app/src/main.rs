//! Point d'entrée de Projekt v3 : affiche la version.

fn main() {
    println!("Projekt {}", env!("CARGO_PKG_VERSION"));
}
