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

/// Variable qui active la mesure du coût par image (`PROJEKT_PROFIL=1`, ou `gpu`) : une ligne par
/// seconde sur la sortie d'erreur, voir docs/essai-gui.md.
pub const VARIABLE_PROFIL: &str = "PROJEKT_PROFIL";

/// Moyennes, sur une seconde, du coût par image (millisecondes) des étapes d'une image.
pub struct Profil {
    /// Attendre la fin du travail GPU à chaque image (`PROJEKT_PROFIL=gpu`) pour compter son coût.
    pub gpu: bool,
    depuis: std::time::Instant,
    images: u32,
    /// Somme par étape : évaluation du moteur, aperçus, éditeur de nœuds, image entière.
    somme: [f64; 4],
    evalues: u64,
}

impl Profil {
    pub fn depuis_env() -> Option<Self> {
        let v = std::env::var(VARIABLE_PROFIL).ok();
        matches!(v.as_deref(), Some("1" | "gpu"))
            .then(|| Self { gpu: v.as_deref() == Some("gpu"), depuis: std::time::Instant::now(), images: 0, somme: [0.0; 4], evalues: 0 })
    }

    /// Enregistre une image : durées en millisecondes (évaluation, aperçus, éditeur, total) et
    /// nombre de nœuds évalués.
    pub fn image(&mut self, ms: [f64; 4], evalues: usize) {
        self.images += 1;
        self.evalues += evalues as u64;
        for (s, m) in self.somme.iter_mut().zip(ms) {
            *s += m;
        }
        let ecoule = self.depuis.elapsed().as_secs_f64();
        if ecoule >= 1.0 {
            let n = f64::from(self.images);
            eprintln!(
                "profil : {:.0} i/s | evaluation {:.2} ms | apercus {:.2} ms | editeur {:.2} ms | image {:.2} ms | {:.0} nœuds evalues/image",
                n / ecoule,
                self.somme[0] / n,
                self.somme[1] / n,
                self.somme[2] / n,
                self.somme[3] / n,
                self.evalues as f64 / n,
            );
            *self = Self { gpu: self.gpu, depuis: std::time::Instant::now(), images: 0, somme: [0.0; 4], evalues: 0 };
        }
    }
}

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

    /// Dépôt de fichiers demandé par un scénario (le serveur X privé ne sait pas simuler un
    /// glisser-déposer venu du gestionnaire de fichiers) : le scénario écrit les chemins, un par
    /// ligne, dans `<fichier de positions>.depot`. Le fichier est lu puis supprimé.
    pub fn depot_demande(&self) -> Vec<PathBuf> {
        let fichier = self.chemin.with_extension("json.depot");
        let Ok(texte) = std::fs::read_to_string(&fichier) else {
            return vec![];
        };
        let _ = std::fs::remove_file(&fichier);
        texte
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect()
    }

    /// Écrit la zone de l'éditeur, le zoom de la vue et les en-têtes `titres` (identifiant, nom, rectangle) si
    /// leur contenu a changé. Écriture atomique : le scénario ne lit jamais un fichier partiel.
    pub fn ecrire(&mut self, zone: Rect, echelle: f32, zoom: f32, titres: &[(NodeId, String, Rect)]) -> Result<(), String> {
        self.ecrire_etat(zone, echelle, zoom, titres, &Etat::default())
    }

    /// Comme [`Self::ecrire`], avec l'état de l'interface (panneau, niveau, cadres, arborescence).
    pub fn ecrire_etat(&mut self, zone: Rect, echelle: f32, zoom: f32, titres: &[(NodeId, String, Rect)], etat: &Etat) -> Result<(), String> {
        let liste = |l: &[(NodeId, String, Rect)]| -> Vec<Value> {
            l.iter().map(|(id, nom, r)| json!({ "id": id.0, "nom": nom, "rect": rect_json(*r) })).collect()
        };
        let texte = json!({
            "echelle": echelle,
            "zoom": zoom,
            "zone": rect_json(zone),
            "noeuds": liste(titres),
            "cadres": liste(&etat.cadres),
            "arbre": liste(&etat.arbre),
            "panneau": etat.panneau,
            "niveau": etat.niveau,
            "bouton_remonter": etat.remonter.map(rect_json),
            "source_audio": etat.source_audio.map(rect_json),
        })
        .to_string();
        if texte == self.dernier {
            return Ok(());
        }
        ecrire_atomique(&self.chemin, &texte)?;
        self.dernier = texte;
        Ok(())
    }
}

/// État de l'interface relevé pour les scénarios : nœud affiché dans le panneau de paramètres,
/// niveau ouvert, cadres entiers des nœuds, lignes de l'arborescence, bouton « Remonter » et liste
/// « Son à analyser ».
#[derive(Default)]
pub struct Etat {
    pub panneau: Option<String>,
    pub niveau: String,
    pub cadres: Vec<(NodeId, String, Rect)>,
    pub arbre: Vec<(NodeId, String, Rect)>,
    pub remonter: Option<Rect>,
    /// Liste « Son à analyser » du panneau (nœud `audio.analysis`), si elle est affichée.
    pub source_audio: Option<Rect>,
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
    fn le_depot_demande_est_lu_puis_supprime() {
        let dossier =
            std::env::temp_dir().join(format!("projekt-essai-depot-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let chemin = dossier.join("positions.json");
        let p = Positions::depuis(Some("1"), Some(chemin.clone())).unwrap();
        assert!(p.depot_demande().is_empty());
        std::fs::write(
            dossier.join("positions.json.depot"),
            "/a/b.mp3\n\n /c/d.png \n",
        )
        .unwrap();
        assert_eq!(
            p.depot_demande(),
            vec![PathBuf::from("/a/b.mp3"), PathBuf::from("/c/d.png")]
        );
        assert!(p.depot_demande().is_empty());
        std::fs::remove_dir_all(&dossier).unwrap();
    }

    #[test]
    fn ecrit_les_titres_sans_reecrire_un_contenu_identique() {
        let dossier = std::env::temp_dir().join(format!("projekt-essai-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let chemin = dossier.join("positions.json");
        let mut p = Positions::depuis(Some("1"), Some(chemin.clone())).unwrap();
        let zone = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
        let titres = [(NodeId(7), "Bruit de repli".to_string(), Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(90.0, 18.0)))];
        p.ecrire(zone, 1.0, 1.0, &titres).unwrap();
        let texte = std::fs::read_to_string(&chemin).unwrap();
        let json: Value = serde_json::from_str(&texte).unwrap();
        assert_eq!(json["noeuds"][0]["nom"], "Bruit de repli");
        assert_eq!(json["noeuds"][0]["id"], 7);
        assert_eq!(json["noeuds"][0]["rect"]["largeur"], 90.0);
        assert_eq!(json["zone"]["hauteur"], 600.0);
        std::fs::remove_file(&chemin).unwrap();
        p.ecrire(zone, 1.0, 1.0, &titres).unwrap();
        assert!(!chemin.exists(), "un contenu identique n'est pas réécrit");
        std::fs::remove_dir_all(&dossier).unwrap();
    }
}
