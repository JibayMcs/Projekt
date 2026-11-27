//! Aides d'essai du banc visuel (`scripts/essai-gui.sh`).
//!
//! Inactives sauf si `PROJEKT_ESSAI=1` : sans cette variable, [`Positions::depuis_env`] renvoie
//! `None` et l'éditeur n'écrit rien de plus qu'avant.
//!
//! Avec `PROJEKT_ESSAI_POSITIONS=<fichier>`, l'éditeur écrit en JSON, à chaque image où elles
//! changent, la zone de l'éditeur et la position à l'écran des en-têtes des nœuds du niveau
//! affiché. Un scénario retrouve ainsi un nœud par son nom et double-clique sur son en-tête.
//! Coordonnées en points egui, relatives à la fenêtre ; `echelle` donne les pixels par point.

use std::path::{Path, PathBuf};

use egui::Rect;
use projekt_graph::NodeId;
use serde_json::{Value, json};

pub const VARIABLE_ACTIVATION: &str = "PROJEKT_ESSAI";
pub const VARIABLE_POSITIONS: &str = "PROJEKT_ESSAI_POSITIONS";

/// Écriture des positions des nœuds : fichier cible et dernier contenu écrit (pour ne réécrire
/// que les changements).
pub struct Positions {
    chemin: PathBuf,
    dernier: String,
}

impl Positions {
    /// Les aides d'essai telles que les donnent les variables d'environnement.
    pub fn depuis_env() -> Option<Self> {
        let activation = std::env::var(VARIABLE_ACTIVATION).ok();
        let chemin = std::env::var_os(VARIABLE_POSITIONS).map(PathBuf::from);
        Self::depuis(activation.as_deref(), chemin)
    }

    /// Les aides d'essai : actives seulement si `activation` vaut `1` et qu'un fichier de
    /// positions est donné.
    pub fn depuis(activation: Option<&str>, chemin: Option<PathBuf>) -> Option<Self> {
        if activation != Some("1") {
            return None;
        }
        Some(Self { chemin: chemin?, dernier: String::new() })
    }

    /// Écrit la zone de l'éditeur et les en-têtes `titres` (identifiant, nom, rectangle) si
    /// leur contenu a changé. Écriture atomique : le scénario ne lit jamais un fichier partiel.
    pub fn ecrire(&mut self, zone: Rect, echelle: f32, titres: &[(NodeId, String, Rect)]) -> Result<(), String> {
        let noeuds: Vec<Value> = titres
            .iter()
            .map(|(id, nom, r)| json!({ "id": id.0, "nom": nom, "rect": rect_json(*r) }))
            .collect();
        let texte = json!({ "echelle": echelle, "zone": rect_json(zone), "noeuds": noeuds }).to_string();
        if texte == self.dernier {
            return Ok(());
        }
        ecrire_atomique(&self.chemin, &texte)?;
        self.dernier = texte;
        Ok(())
    }
}

fn rect_json(r: Rect) -> Value {
    json!({ "x": r.min.x, "y": r.min.y, "largeur": r.width(), "hauteur": r.height() })
}

fn ecrire_atomique(chemin: &Path, texte: &str) -> Result<(), String> {
    let tmp = chemin.with_extension("json.tmp");
    std::fs::write(&tmp, texte).map_err(|e| format!("écriture de {} : {e}", tmp.display()))?;
    std::fs::rename(&tmp, chemin).map_err(|e| format!("écriture de {} : {e}", chemin.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inactives_sans_la_variable() {
        assert!(Positions::depuis(None, Some("p.json".into())).is_none());
        assert!(Positions::depuis(Some("0"), Some("p.json".into())).is_none());
        assert!(Positions::depuis(Some("1"), None).is_none());
        assert!(Positions::depuis(Some("1"), Some("p.json".into())).is_some());
    }

    #[test]
    fn ecrit_les_titres_sans_reecrire_un_contenu_identique() {
        let dossier = std::env::temp_dir().join(format!("projekt-essai-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let chemin = dossier.join("positions.json");
        let mut p = Positions::depuis(Some("1"), Some(chemin.clone())).unwrap();
        let zone = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
        let titres = [(NodeId(7), "Bruit de repli".to_string(), Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(90.0, 18.0)))];
        p.ecrire(zone, 1.0, &titres).unwrap();
        let texte = std::fs::read_to_string(&chemin).unwrap();
        let json: Value = serde_json::from_str(&texte).unwrap();
        assert_eq!(json["noeuds"][0]["nom"], "Bruit de repli");
        assert_eq!(json["noeuds"][0]["id"], 7);
        assert_eq!(json["noeuds"][0]["rect"]["largeur"], 90.0);
        assert_eq!(json["zone"]["hauteur"], 600.0);
        std::fs::remove_file(&chemin).unwrap();
        p.ecrire(zone, 1.0, &titres).unwrap();
        assert!(!chemin.exists(), "un contenu identique n'est pas réécrit");
        std::fs::remove_dir_all(&dossier).unwrap();
    }
}
