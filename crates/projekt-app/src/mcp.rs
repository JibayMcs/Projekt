//! Serveur MCP intégré : démarrage, et hôte qui agit sur le projet pour les outils.
//!
//! [`HoteMcp`] ne dépend pas de l'interface : l'application le construit à chaque image avec
//! son `History` et son moteur, puis traite les requêtes en attente (voir `app.rs`). Toute
//! modification passe par `History`, donc apparaît dans l'éditeur à l'image suivante et se
//! s'annule par Ctrl+Z comme un geste de l'utilisateur.

use projekt_engine::Engine;
use projekt_graph::{History, NodeId};
use projekt_link::{LinkSnapshot, SLOTS};
use projekt_mcp::{
    CommandeMcp, EtatGraphe, ErreurCommande, ErreurNoeud, Hote, Pont, RapportErreurs, ResultatHistorique,
    ResultatLot, ServeurMcp, appliquer_commandes, demarrer, png_borne,
};
use serde_json::{Value, json};

/// Variable d'environnement : `0`, `false`, `off` ou `non` désactivent le serveur MCP.
pub const VARIABLE_ACTIVATION: &str = "PROJEKT_MCP";

/// Décide si le serveur MCP démarre au lancement : non si `--sans-mcp` est donné ou si la
/// variable [`VARIABLE_ACTIVATION`] le désactive.
pub fn demande_active(sans_mcp: bool, variable: Option<&str>) -> bool {
    if sans_mcp {
        return false;
    }
    !matches!(variable.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("0" | "false" | "off" | "non"))
}

/// Serveur en marche et son pont, à traiter une fois par image.
pub struct Mcp {
    pub serveur: ServeurMcp,
    pub pont: Pont,
}

/// Démarre le serveur sur `127.0.0.1:port`. Un port occupé donne un message, pas une erreur fatale.
pub fn lancer(port: u16) -> Result<Mcp, String> {
    match demarrer(port) {
        Ok((serveur, pont)) => Ok(Mcp { serveur, pont }),
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => Err(format!(
            "serveur MCP non démarré : 127.0.0.1:{port} est déjà occupé (PROJEKT_MCP_PORT change le port, --sans-mcp le désactive)"
        )),
        Err(e) => Err(format!("serveur MCP non démarré sur 127.0.0.1:{port} : {e}")),
    }
}

/// Hôte du serveur : le projet (`History`), le moteur de rendu s'il existe, le composant
/// affiché et l'instant d'évaluation. Sans moteur (pas de GPU), les outils de rendu répondent
/// par une erreur claire, et les modifications et l'annulation restent disponibles.
pub struct HoteMcp<'a> {
    pub history: &'a mut History,
    pub moteur: Option<&'a mut Engine>,
    /// Composant ouvert dans l'éditeur (`None` : racine).
    pub composant: Option<NodeId>,
    /// Temps de l'image en cours (secondes) : les lectures évaluent à cet instant, donc ne font
    /// pas avancer les nœuds temporels (rétroaction) au-delà de l'image.
    pub temps: f32,
}

impl HoteMcp<'_> {
    fn etat_historique(&self, effectue: bool) -> ResultatHistorique {
        ResultatHistorique {
            effectue,
            peut_annuler: self.history.can_undo(),
            peut_refaire: self.history.can_redo(),
            revision: self.history.graph().revision(),
        }
    }
}

/// Premier nœud `sortie.ecran` du graphe : la sortie rendue par défaut.
fn sortie_par_defaut(graphe: &projekt_graph::Graph) -> Option<NodeId> {
    graphe.nodes().find(|n| n.kind == "sortie.ecran").map(|n| n.id)
}

impl Hote for HoteMcp<'_> {
    fn graphe(&mut self) -> EtatGraphe {
        EtatGraphe {
            graphe: self.history.graph().clone(),
            composant_courant: self.composant,
            peut_annuler: self.history.can_undo(),
            peut_refaire: self.history.can_redo(),
        }
    }

    fn appliquer(&mut self, commandes: Vec<CommandeMcp>) -> Result<ResultatLot, Vec<ErreurCommande>> {
        appliquer_commandes(&mut *self.history, commandes)
    }

    fn erreurs(&mut self) -> RapportErreurs {
        let Some(moteur) = self.moteur.as_deref_mut() else {
            return RapportErreurs { erreurs: vec![], note: Some(SANS_GPU.into()) };
        };
        // Évaluation des nœuds comme à chaque image, pour que les erreurs soient à jour.
        let ids: Vec<NodeId> = self.history.graph().nodes().map(|n| n.id).collect();
        if let Err(e) = moteur.evaluate(self.history.graph(), self.temps, &ids) {
            return RapportErreurs { erreurs: vec![], note: Some(e.to_string()) };
        }
        let erreurs = self
            .history
            .graph()
            .nodes()
            .filter_map(|n| {
                moteur.erreur(n.id).map(|m| ErreurNoeud {
                    noeud: n.id.0,
                    kind: n.kind.clone(),
                    nom: n.nom.clone(),
                    message: m.to_string(),
                })
            })
            .collect();
        RapportErreurs { erreurs, note: None }
    }

    fn snapshot(&mut self, noeud: Option<NodeId>, taille_max: u32) -> Result<Vec<u8>, String> {
        let Some(moteur) = self.moteur.as_deref_mut() else { return Err(SANS_GPU.into()) };
        let graphe = self.history.graph();
        let cible = match noeud {
            Some(n) if graphe.node(n).is_some() => n,
            Some(n) => return Err(format!("nœud {} introuvable", n.0)),
            None => sortie_par_defaut(graphe)
                .ok_or("le projet n'a pas de nœud sortie.ecran : indiquez le nœud à voir (noeud)")?,
        };
        moteur.evaluate(graphe, self.temps, &[cible]).map_err(|e| e.to_string())?;
        if let Some(e) = moteur.erreur(cible) {
            return Err(format!("nœud en erreur : {e}"));
        }
        let image = moteur.read_rgba8(cible).map_err(|e| e.to_string())?;
        png_borne(&image, taille_max)
    }

    fn annuler(&mut self) -> Result<ResultatHistorique, String> {
        let effectue = self.history.undo().map_err(|e| e.to_string())?.is_some();
        Ok(self.etat_historique(effectue))
    }

    fn refaire(&mut self) -> Result<ResultatHistorique, String> {
        let effectue = self.history.redo().map_err(|e| e.to_string())?.is_some();
        Ok(self.etat_historique(effectue))
    }

    fn ableton(&mut self) -> Option<Value> {
        self.moteur.as_deref().and_then(Engine::ableton).map(etat_ableton)
    }
}

const SANS_GPU: &str = "rendu indisponible : aucun adaptateur GPU";

/// Instantané Ableton (Projekt Link) lisible par un agent : tempo, position, slots présents.
pub fn etat_ableton(s: &LinkSnapshot) -> Value {
    let t = s.transport();
    let slots: Vec<Value> = (0..SLOTS as u8)
        .filter(|&i| s.present(i))
        .map(|i| {
            json!({
                "slot": i,
                "macros": (0..projekt_link::MACROS as u8).map(|m| s.macro_value(i, m)).collect::<Vec<f32>>(),
                "niveau_rms": s.level_rms(i),
                "niveau_crete": s.level_peak(i),
                "genre": s.slot(i).map(|x| x.kind.clone()).unwrap_or_default(),
            })
        })
        .collect();
    json!({
        "tempo": t.bpm,
        "lecture": t.playing,
        "position": s.position(),
        "signature": [t.num, t.den],
        "slots": slots,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::{Command, Graph, ParamValue};
    use projekt_mcp::{NoeudMcp, PortMcp};

    #[test]
    fn la_demande_suit_l_option_et_la_variable() {
        assert!(demande_active(false, None));
        assert!(demande_active(false, Some("1")));
        assert!(!demande_active(true, None));
        assert!(!demande_active(false, Some("0")));
        assert!(!demande_active(false, Some(" OFF ")));
        assert!(!demande_active(false, Some("false")));
    }

    #[test]
    fn un_ajout_par_lot_s_annule_par_undo() {
        let mut history = History::new(Graph::new());
        {
            let mut hote = HoteMcp { history: &mut history, moteur: None, composant: None, temps: 0.0 };
            let commandes = vec![
                CommandeMcp::AjouterNoeud {
                    kind: "texture.couleur".into(),
                    position: [0.0, 0.0],
                    nom: None,
                    ref_: Some("c".into()),
                    params: Default::default(),
                },
                CommandeMcp::AjouterNoeud {
                    kind: "sortie.ecran".into(),
                    position: [240.0, 0.0],
                    nom: None,
                    ref_: Some("s".into()),
                    params: Default::default(),
                },
                CommandeMcp::Relier {
                    de: PortMcp { noeud: NoeudMcp::Ref("c".into()), port: "sortie".into() },
                    vers: PortMcp { noeud: NoeudMcp::Ref("s".into()), port: "entree".into() },
                },
            ];
            let r = hote.appliquer(commandes).expect("lot valide");
            assert_eq!(r.ids_crees.len(), 2);
            assert_eq!(hote.graphe().graphe.nodes().count(), 2);
            let annule = hote.annuler().unwrap();
            assert!(annule.effectue && annule.peut_refaire && !annule.peut_annuler);
            assert_eq!(hote.graphe().graphe.nodes().count(), 0, "un seul undo annule le lot entier");
            assert!(!hote.annuler().unwrap().effectue, "rien à annuler");
            assert!(hote.refaire().unwrap().effectue);
            assert_eq!(hote.graphe().graphe.nodes().count(), 2);
        }
    }

    #[test]
    fn une_commande_invalide_n_modifie_rien() {
        let mut history = History::new(Graph::new());
        let mut hote = HoteMcp { history: &mut history, moteur: None, composant: None, temps: 0.0 };
        let r = hote.appliquer(vec![CommandeMcp::AjouterNoeud {
            kind: "n.inexistant".into(),
            position: [0.0, 0.0],
            nom: None,
            ref_: None,
            params: Default::default(),
        }]);
        assert!(r.is_err());
        assert_eq!(hote.graphe().graphe.nodes().count(), 0);
        assert!(!hote.graphe().peut_annuler);
    }

    #[test]
    fn sans_gpu_les_outils_de_rendu_repondent_clairement() {
        let mut history = History::new(Graph::new());
        let mut hote = HoteMcp { history: &mut history, moteur: None, composant: None, temps: 0.0 };
        assert!(hote.snapshot(None, 64).is_err());
        assert!(hote.erreurs().note.is_some());
        assert!(hote.ableton().is_none());
    }

    #[test]
    fn la_valeur_d_un_parametre_passe_par_history() {
        let mut history = History::new(Graph::new());
        history.apply(Command::AddNode { kind: "texture.couleur".into(), position: [0.0, 0.0], nom: None }).unwrap();
        let id = history.graph().nodes().next().unwrap().id;
        let mut hote = HoteMcp { history: &mut history, moteur: None, composant: None, temps: 0.0 };
        let r = hote.appliquer(vec![CommandeMcp::ReglerParametre {
            noeud: NoeudMcp::Id(id.0),
            param: "couleur".into(),
            valeur: json!([0.0, 1.0, 0.0, 1.0]),
        }]);
        assert!(r.is_ok(), "{r:?}");
        let v = hote.graphe().graphe.node(id).unwrap().params.get("couleur").cloned();
        assert!(matches!(v, Some(ParamValue::Couleur(_))), "{v:?}");
    }
}
