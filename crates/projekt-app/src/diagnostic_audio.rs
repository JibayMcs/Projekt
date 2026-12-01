//! Diagnostic de la source d'un nœud `audio.analysis` en source Périphérique : niveau capté
//! (vumètre) et alerte quand le périphérique est ouvert sans aucun son depuis quelques secondes.
//! L'alerte est une invitation à vérifier, pas un constat : une sortie sans musique reste muette
//! sans qu'il y ait de faute (par exemple une carte son externe dont la musique part ailleurs).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use egui::{Color32, Rect, Vec2};
use projekt_graph::{NodeId, ParamValue};

use crate::theme;

/// Niveau capté en dessous duquel le périphérique est tenu pour silencieux.
pub const SEUIL_SILENCE: f32 = 0.001;

/// Durée sans son, le périphérique étant ouvert, avant d'afficher l'alerte.
pub const DELAI_ALERTE: Duration = Duration::from_secs(4);

/// Valeur du paramètre `source` d'un `audio.analysis` : périphérique (défaut, projets existants).
pub const SOURCE_PERIPHERIQUE: i32 = 0;

/// Valeur du paramètre `source` d'un `audio.analysis` : fichier.
pub const SOURCE_FICHIER: i32 = 1;

/// Vrai si le nœud `audio.analysis` lit un fichier. Un paramètre absent vaut le défaut (périphérique).
pub fn mode_fichier(source: Option<&ParamValue>) -> bool {
    matches!(source, Some(ParamValue::Int(v)) if *v == SOURCE_FICHIER)
}

/// Nom affiché pour la source d'un périphérique (vide : entrée par défaut du système).
pub fn nom_source(peripherique: &str) -> &str {
    if peripherique.is_empty() { "l'entrée par défaut du système" } else { peripherique }
}

/// Message de l'alerte « aucun son » pour le périphérique `peripherique`.
pub fn message_alerte(peripherique: &str) -> String {
    format!(
        "aucun son capté depuis {} s sur {} ; si de la musique joue, vérifiez qu'elle part vers ce périphérique",
        DELAI_ALERTE.as_secs(),
        nom_source(peripherique)
    )
}

/// Depuis quand chaque nœud capte un périphérique ouvert sans son.
#[derive(Default)]
pub struct Silences {
    depuis: BTreeMap<NodeId, Instant>,
}

impl Silences {
    /// Mise à jour d'un nœud à l'image courante. `niveau` : niveau RMS capté avant gain, `None`
    /// si le périphérique du nœud n'est pas ouvert. Un nœud qui n'est pas en silence repart à zéro.
    pub fn suivre(&mut self, n: NodeId, niveau: Option<f32>, maintenant: Instant) {
        match niveau {
            Some(v) if v < SEUIL_SILENCE => {
                self.depuis.entry(n).or_insert(maintenant);
            }
            _ => {
                self.depuis.remove(&n);
            }
        }
    }

    /// Vrai si le nœud n'a capté aucun son depuis au moins [`DELAI_ALERTE`].
    pub fn alerte(&self, n: NodeId, maintenant: Instant) -> bool {
        self.depuis.get(&n).is_some_and(|t| maintenant.saturating_duration_since(*t) >= DELAI_ALERTE)
    }

    /// Oublie les nœuds absents de `vivants` (supprimés du graphe).
    pub fn garder(&mut self, vivants: &[NodeId]) {
        self.depuis.retain(|n, _| vivants.contains(n));
    }
}

/// Vumètre horizontal de `largeur` points sur `epaisseur` : barre pleine proportionnelle à
/// `niveau` (0 à 1), rouge près de la saturation.
pub fn vumetre(ui: &mut egui::Ui, largeur: f32, niveau: f32, epaisseur: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(largeur, epaisseur), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 2.0, Color32::from_black_alpha(110));
    let n = niveau.clamp(0.0, 1.0);
    if n > 0.0 {
        let couleur = if n > 0.9 { theme::ERREUR } else { theme::ACCENT };
        let barre = Rect::from_min_max(rect.min, egui::pos2(rect.min.x + rect.width() * n, rect.max.y));
        painter.rect_filled(barre, 2.0, couleur);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_alerte_attend_le_delai_sans_son() {
        let mut s = Silences::default();
        let n = NodeId(7);
        let t0 = Instant::now();
        s.suivre(n, Some(0.0), t0);
        assert!(!s.alerte(n, t0 + DELAI_ALERTE - Duration::from_millis(1)));
        assert!(s.alerte(n, t0 + DELAI_ALERTE));
    }

    #[test]
    fn un_son_ou_une_entree_fermee_remet_le_compteur_a_zero() {
        let mut s = Silences::default();
        let n = NodeId(3);
        let t0 = Instant::now();
        s.suivre(n, Some(0.0), t0);
        s.suivre(n, Some(0.5), t0 + Duration::from_secs(10));
        assert!(!s.alerte(n, t0 + Duration::from_secs(20)), "du son : pas d'alerte");
        s.suivre(n, None, t0 + Duration::from_secs(20));
        s.suivre(n, Some(0.0), t0 + Duration::from_secs(21));
        assert!(!s.alerte(n, t0 + Duration::from_secs(22)), "compteur repris à l'ouverture");
    }

    #[test]
    fn mode_fichier_suit_le_parametre_source() {
        assert!(mode_fichier(Some(&ParamValue::Int(1))));
        assert!(!mode_fichier(Some(&ParamValue::Int(0))));
        assert!(!mode_fichier(None), "projet ancien : périphérique");
    }

    #[test]
    fn le_message_nomme_la_source_sans_accuser() {
        assert_eq!(
            message_alerte("sortie : Speakers (UMC404HD)"),
            "aucun son capté depuis 4 s sur sortie : Speakers (UMC404HD) ; si de la musique joue, vérifiez qu'elle part vers ce périphérique"
        );
        // La sortie système est aussi concernée : c'est le cas du testeur Windows.
        assert!(message_alerte("sortie système").contains("sur sortie système ;"));
        assert!(message_alerte("").contains("entrée par défaut du système"));
    }

    #[test]
    fn le_niveau_sous_le_seuil_seul_declenche_le_silence() {
        // Le niveau est celui capté avant gain : un son présent ne lève pas l'alerte, et `None`
        // (rien d'ouvert) ne l'arme jamais.
        let mut s = Silences::default();
        let n = NodeId(11);
        let t0 = Instant::now();
        s.suivre(n, None, t0);
        assert!(!s.alerte(n, t0 + DELAI_ALERTE * 2));
        s.suivre(n, Some(SEUIL_SILENCE), t0);
        assert!(!s.alerte(n, t0 + DELAI_ALERTE * 2), "au seuil : pas de silence");
        s.suivre(n, Some(SEUIL_SILENCE / 2.0), t0);
        assert!(s.alerte(n, t0 + DELAI_ALERTE));
    }
}
