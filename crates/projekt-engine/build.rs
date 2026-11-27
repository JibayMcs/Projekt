//! Découverte des fichiers d'opérateurs : chaque fichier `src/operateurs/*.rs` devient un module,
//! sans liste à tenir à jour (ajouter un opérateur = ajouter un fichier). Le module généré est
//! inclus par `src/lib.rs` ; l'enregistrement lui-même passe par `inventory`.

use std::path::Path;

fn main() {
    let dossier = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("src/operateurs");
    println!("cargo:rerun-if-changed={}", dossier.display());
    let mut fichiers: Vec<_> = std::fs::read_dir(&dossier)
        .map(|it| it.filter_map(|e| e.ok()).map(|e| e.path()).collect())
        .unwrap_or_default();
    fichiers.retain(|p| p.extension().is_some_and(|x| x == "rs"));
    fichiers.sort();
    let mut code = String::new();
    for f in &fichiers {
        let nom = f.file_stem().unwrap().to_string_lossy();
        assert!(
            nom.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !nom.starts_with(|c: char| c.is_ascii_digit()),
            "nom de fichier d'opérateur invalide (lettres, chiffres et _ seulement) : {}",
            f.display()
        );
        code.push_str(&format!("#[path = {:?}]\nmod {nom};\n", f.display().to_string()));
    }
    let sortie = Path::new(&std::env::var("OUT_DIR").unwrap()).join("operateurs.rs");
    std::fs::write(sortie, code).unwrap();
}
