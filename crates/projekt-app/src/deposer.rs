//! Glisser-déposer de fichiers depuis le gestionnaire de fichiers : le type du fichier (son
//! extension) donne le nœud à créer, au point où le fichier est déposé.

use std::path::{Path, PathBuf};

use projekt_graph::composant;

/// Ce qu'un fichier déposé devient.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Depot {
    /// Un nœud de ce type, dont le paramètre `fichier` est le chemin.
    Noeud(&'static str),
    /// Composant `.projekt-comp` à importer.
    Composant,
    /// Projet `.projekt` à ouvrir.
    Projet,
}

const VIDEO: &[&str] = &["mp4", "mov", "mkv", "webm", "avi", "m4v"];
const IMAGE: &[&str] = &["png", "jpg", "jpeg", "webp"];
const AUDIO: &[&str] = &["mp3", "wav", "flac", "ogg", "m4a", "aac"];
const GLTF: &[&str] = &["gltf", "glb"];

/// Décide de ce que devient un fichier d'après son extension (insensible à la casse).
pub fn classer(chemin: &Path) -> Option<Depot> {
    let ext = chemin.extension()?.to_string_lossy().to_lowercase();
    let ext = ext.as_str();
    if ext == composant::EXTENSION {
        Some(Depot::Composant)
    } else if ext == "projekt" {
        Some(Depot::Projet)
    } else if VIDEO.contains(&ext) {
        Some(Depot::Noeud("texture.video"))
    } else if IMAGE.contains(&ext) {
        Some(Depot::Noeud("texture.image"))
    } else if AUDIO.contains(&ext) {
        Some(Depot::Noeud("audio.lecteur"))
    } else if GLTF.contains(&ext) {
        Some(Depot::Noeud("geometrie.import_gltf"))
    } else {
        None
    }
}

/// Phrase décrivant ce que le dépôt de ces fichiers va créer (surcouche pendant le survol).
pub fn resume(chemins: &[PathBuf]) -> String {
    let mut parties: Vec<String> = Vec::new();
    let mut inconnus = 0;
    for c in chemins {
        let nom = c
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match classer(c) {
            Some(Depot::Noeud(kind)) => {
                let libelle = projekt_graph::registry()
                    .get(kind)
                    .map_or(kind.to_string(), |k| k.libelle.clone());
                parties.push(format!("{nom} : nœud « {libelle} »"));
            }
            Some(Depot::Composant) => parties.push(format!("{nom} : composant importé")),
            Some(Depot::Projet) => parties.push(format!("{nom} : projet ouvert")),
            None => inconnus += 1,
        }
    }
    if inconnus > 0 {
        parties.push(format!("{inconnus} fichier(s) non pris en charge"));
    }
    parties.join("\n")
}

/// Valeur du paramètre `fichier` : relatif au dossier du projet quand le fichier s'y trouve
/// (le projet reste déplaçable avec ses médias), absolu sinon.
pub fn chemin_pour_projet(fichier: &Path, dossier_projet: Option<&Path>) -> String {
    let relatif = dossier_projet
        .and_then(|d| fichier.strip_prefix(d).ok())
        .filter(|r| !r.as_os_str().is_empty());
    relatif
        .unwrap_or(fichier)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Positions des nœuds créés par un dépôt de plusieurs fichiers : décalées en cascade pour ne
/// pas se superposer.
pub fn positions(origine: [f32; 2], n: usize) -> Vec<[f32; 2]> {
    (0..n)
        .map(|i| [origine[0] + 36.0 * i as f32, origine[1] + 36.0 * i as f32])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_extensions_donnent_le_bon_noeud() {
        let c = |s: &str| classer(Path::new(s));
        assert_eq!(c("a/clip.MP4"), Some(Depot::Noeud("texture.video")));
        assert_eq!(c("photo.jpeg"), Some(Depot::Noeud("texture.image")));
        assert_eq!(c("son.flac"), Some(Depot::Noeud("audio.lecteur")));
        assert_eq!(c("modele.glb"), Some(Depot::Noeud("geometrie.import_gltf")));
        assert_eq!(c("flou.projekt-comp"), Some(Depot::Composant));
        assert_eq!(c("soleil.projekt"), Some(Depot::Projet));
        assert_eq!(c("notes.txt"), None);
        assert_eq!(c("sans_extension"), None);
    }

    #[test]
    fn chaque_noeud_cree_existe_et_a_un_parametre_fichier() {
        for ext in ["mp4", "png", "mp3", "gltf"] {
            let Some(Depot::Noeud(kind)) = classer(Path::new(&format!("x.{ext}"))) else {
                panic!("{ext}")
            };
            let def = projekt_graph::registry()
                .get(kind)
                .unwrap_or_else(|| panic!("{kind}"));
            assert!(def.parametre("fichier").is_some(), "{kind}");
        }
    }

    #[test]
    fn le_chemin_est_relatif_au_projet_quand_il_s_y_trouve() {
        let projet = Path::new("/home/a/projet");
        assert_eq!(
            chemin_pour_projet(Path::new("/home/a/projet/media/v.mp4"), Some(projet)),
            "media/v.mp4"
        );
        assert_eq!(
            chemin_pour_projet(Path::new("/ailleurs/v.mp4"), Some(projet)),
            "/ailleurs/v.mp4"
        );
        assert_eq!(
            chemin_pour_projet(Path::new("/ailleurs/v.mp4"), None),
            "/ailleurs/v.mp4"
        );
    }

    #[test]
    fn le_resume_decrit_les_fichiers() {
        let r = resume(&[PathBuf::from("/x/a.mp3"), PathBuf::from("/x/b.zip")]);
        assert!(r.contains("a.mp3 : nœud « Lecteur audio »"), "{r}");
        assert!(r.contains("1 fichier(s) non pris en charge"), "{r}");
        assert_eq!(positions([0.0, 0.0], 3)[2], [72.0, 72.0]);
    }
}
