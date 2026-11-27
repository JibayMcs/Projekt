//! Aides communes aux nœuds qui lisent un fichier (image, vidéo) : chemins relatifs au
//! projet et ajustement d'une source dans la texture de sortie.

use std::path::{Path, PathBuf};

/// Chemin réel d'un fichier désigné par un paramètre : un chemin relatif se lit depuis le
/// dossier du fichier projet (sinon depuis le dossier courant).
pub fn resoudre_chemin(chemin: &str, dossier_projet: Option<&Path>) -> PathBuf {
    let c = Path::new(chemin.trim());
    match dossier_projet {
        Some(d) if c.is_relative() => d.join(c),
        _ => c.to_path_buf(),
    }
}

/// Écrit `chemin` en relatif au dossier du projet quand il s'y trouve (ou en dessous),
/// pour que le projet reste déplaçable avec ses médias. Sinon, le chemin est rendu tel quel.
pub fn relativiser(chemin: &str, dossier_projet: &Path) -> String {
    let c = Path::new(chemin.trim());
    if c.is_absolute()
        && let Ok(r) = c.strip_prefix(dossier_projet)
        && !r.as_os_str().is_empty()
    {
        return r.to_string_lossy().into_owned();
    }
    chemin.to_string()
}

/// Manière de placer une source de ratio différent dans la sortie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ajustement {
    /// Couvre toute la sortie, la source déborde et est rognée.
    Remplir,
    /// Toute la source est visible, le reste de la sortie est transparent.
    ToutMontrer,
    /// Déforme la source pour couvrir exactement la sortie.
    Etirer,
}

impl Ajustement {
    /// Depuis la valeur du paramètre « ajustement » (liste Remplir, Tout montrer, Étirer).
    pub fn depuis_entier(i: i32) -> Self {
        match i {
            1 => Ajustement::ToutMontrer,
            2 => Ajustement::Etirer,
            _ => Ajustement::Remplir,
        }
    }

    /// Échelle des coordonnées : `uv_source = (uv_sortie - 0,5) * echelle + 0,5`. Une
    /// échelle supérieure à 1 sur un axe laisse des bords hors de la source (transparents).
    pub fn echelle(self, source: (u32, u32), sortie: (u32, u32)) -> [f32; 2] {
        let rs = source.0.max(1) as f32 / source.1.max(1) as f32;
        let ro = sortie.0.max(1) as f32 / sortie.1.max(1) as f32;
        let large = rs > ro;
        match self {
            Ajustement::Etirer => [1.0, 1.0],
            Ajustement::ToutMontrer => {
                if large { [1.0, rs / ro] } else { [ro / rs, 1.0] }
            }
            Ajustement::Remplir => {
                if large { [ro / rs, 1.0] } else { [1.0, rs / ro] }
            }
        }
    }
}

/// Code WGSL partagé : coordonnée dans la source, et test « dans la source ».
/// `echelle` vient de [`Ajustement::echelle`].
pub const WGSL_AJUSTEMENT: &str = r#"
fn uv_source(uv: vec2<f32>, echelle: vec2<f32>) -> vec2<f32> {
    return (uv - vec2<f32>(0.5)) * echelle + vec2<f32>(0.5);
}
fn dans_source(c: vec2<f32>) -> bool {
    return c.x >= 0.0 && c.x <= 1.0 && c.y >= 0.0 && c.y <= 1.0;
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chemins_relatifs_au_projet() {
        let d = Path::new("/projets/live");
        assert_eq!(resoudre_chemin("media/a.png", Some(d)), PathBuf::from("/projets/live/media/a.png"));
        assert_eq!(resoudre_chemin("/x/a.png", Some(d)), PathBuf::from("/x/a.png"));
        assert_eq!(resoudre_chemin("a.png", None), PathBuf::from("a.png"));
        assert_eq!(relativiser("/projets/live/media/a.png", d), "media/a.png");
        assert_eq!(relativiser("/autre/a.png", d), "/autre/a.png");
        assert_eq!(relativiser("media/a.png", d), "media/a.png");
    }

    #[test]
    fn ajustements() {
        // Source 2:1 dans une sortie 1:1.
        let (s, o) = ((200, 100), (100, 100));
        assert_eq!(Ajustement::Etirer.echelle(s, o), [1.0, 1.0]);
        assert_eq!(Ajustement::ToutMontrer.echelle(s, o), [1.0, 2.0]);
        assert_eq!(Ajustement::Remplir.echelle(s, o), [0.5, 1.0]);
        // Même ratio : rien ne change.
        assert_eq!(Ajustement::Remplir.echelle((16, 9), (1920, 1080)), [1.0, 1.0]);
        assert_eq!(Ajustement::ToutMontrer.echelle((16, 9), (1920, 1080)), [1.0, 1.0]);
    }
}
