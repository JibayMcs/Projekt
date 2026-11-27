//! Tampon de l'éditeur de code WGSL : la frappe est validée dans le graphe (donc recompilée
//! par le moteur) après un court délai sans frappe, en une seule entrée d'historique.

use std::time::{Duration, Instant};

use projekt_graph::{Command, History, NodeId, ParamValue};

use crate::sync::appliquer;

/// Délai sans frappe avant la recompilation à la volée.
pub const DELAI: Duration = Duration::from_millis(350);

#[derive(Default)]
pub struct TamponCode {
    node: Option<NodeId>,
    pub texte: String,
    derniere_edition: Option<Instant>,
}

impl TamponCode {
    /// Vrai si des modifications attendent encore leur envoi au graphe.
    pub fn en_attente(&self) -> bool {
        self.derniere_edition.is_some()
    }

    fn code_du_graphe(h: &History, n: NodeId) -> String {
        match h.graph().node(n).and_then(|x| x.params.get("code")) {
            Some(ParamValue::Texte(t)) => t.clone(),
            _ => String::new(),
        }
    }

    /// À appeler chaque image avant d'afficher l'éditeur : suit le nœud et le graphe.
    pub fn synchroniser(&mut self, h: &mut History, n: NodeId, maintenant: Instant) {
        if self.node != Some(n) {
            self.envoyer(h, maintenant, true);
            self.node = Some(n);
            self.texte = Self::code_du_graphe(h, n);
            self.derniere_edition = None;
        } else if self.derniere_edition.is_none() {
            // Pas de frappe en cours : le graphe fait foi (annulation, rechargement).
            let g = Self::code_du_graphe(h, n);
            if g != self.texte {
                self.texte = g;
            }
        }
    }

    /// Note une frappe.
    pub fn modifie(&mut self, maintenant: Instant) {
        self.derniere_edition = Some(maintenant);
    }

    /// Envoie le code au graphe si le délai est écoulé (ou `force`). Renvoie une erreur éventuelle.
    pub fn envoyer(&mut self, h: &mut History, maintenant: Instant, force: bool) -> Option<String> {
        let (Some(n), Some(t)) = (self.node, self.derniere_edition) else { return None };
        if !force && maintenant.duration_since(t) < DELAI {
            return None;
        }
        self.derniere_edition = None;
        if h.graph().node(n).is_none() || Self::code_du_graphe(h, n) == self.texte {
            return None;
        }
        appliquer(h, Command::SetParam { node: n, param: "code".into(), value: ParamValue::Texte(self.texte.clone()) }, None)
            .err()
    }

    /// Temps restant avant l'envoi, pour planifier le prochain affichage.
    pub fn reste(&self, maintenant: Instant) -> Option<Duration> {
        self.derniere_edition.map(|t| DELAI.saturating_sub(maintenant.duration_since(t)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::Graph;

    #[test]
    fn la_frappe_est_envoyee_apres_le_delai_en_une_entree() {
        let mut h = History::new(Graph::new());
        let n = appliquer(&mut h, Command::AddNode { kind: "texture.shader".into(), position: [0.0; 2], nom: None }, None)
            .unwrap()
            .unwrap();
        let avant = TamponCode::code_du_graphe(&h, n);
        let t0 = Instant::now();
        let mut b = TamponCode::default();
        b.synchroniser(&mut h, n, t0);
        assert_eq!(b.texte, avant);
        b.texte.push_str("// a");
        b.modifie(t0);
        b.texte.push_str("b");
        b.modifie(t0 + Duration::from_millis(100));
        // Trop tôt : rien n'est envoyé.
        assert!(b.envoyer(&mut h, t0 + Duration::from_millis(200), false).is_none());
        assert_eq!(TamponCode::code_du_graphe(&h, n), avant);
        // Délai écoulé depuis la dernière frappe.
        b.envoyer(&mut h, t0 + Duration::from_millis(600), false);
        assert_eq!(TamponCode::code_du_graphe(&h, n), format!("{avant}// ab"));
        assert!(!b.en_attente());
        h.undo().unwrap();
        assert_eq!(TamponCode::code_du_graphe(&h, n), avant);
        b.synchroniser(&mut h, n, t0);
        assert_eq!(b.texte, avant);
    }
}
