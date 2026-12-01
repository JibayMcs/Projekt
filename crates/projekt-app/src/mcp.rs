//! Serveur MCP intégré : démarrage, et hôte qui agit sur le projet pour les outils.
//!
//! [`HoteMcp`] ne dépend pas de l'interface : l'application le construit à chaque image avec
//! son projet et son moteur, puis traite les requêtes en attente (voir `app.rs`). Toute
//! modification passe par `History`, donc apparaît dans l'éditeur à l'image suivante. Elle est
//! marquée comme venant du MCP : un agent ne peut annuler qu'une modification de même origine
//! (voir [`projekt_mcp::annuler_depuis_mcp`]).

use std::path::{Path, PathBuf};

use projekt_engine::Engine;
use projekt_graph::{NodeId, Origin};
use projekt_link::{LinkSnapshot, SLOTS};
use projekt_mcp::{
    BatchResult, Bridge, CommandError, ErrorReport, GraphState, HistoryResult, Host, McpCommand, McpServer, NodeChannels, NodeError,
    PreviewRequest, PreviewState, SnapshotRequest, TransportRequest, apply_commands, bounded_png, channels_report, redo_from_mcp,
    start_with_wakeup, undo_from_mcp,
};
use serde_json::{Value, json};

use crate::modes_apercu::{ModeApercu, ReglagesApercu};
use crate::projet::{Projet, enregistrer_document};

/// Variable d'environnement : `0`, `false`, `off` ou `no` désactivent le serveur MCP.
pub const VARIABLE_ACTIVATION: &str = "PROJEKT_MCP";

/// Décide si le serveur MCP démarre au lancement : non si `--sans-mcp` est donné ou si la
/// variable [`VARIABLE_ACTIVATION`] le désactive.
pub fn demande_active(sans_mcp: bool, variable: Option<&str>) -> bool {
    if sans_mcp {
        return false;
    }
    !matches!(variable.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("0" | "false" | "off" | "no"))
}

/// Extension des fichiers de projet que le MCP lit ou écrit (sans point, sans tenir compte de la casse).
pub const EXTENSION_PROJET: &str = "projekt";

/// Refuse un chemin qui n'est pas un fichier `.projekt` : le MCP ne lit ni n'écrit d'autre type de fichier.
pub fn verifier_fichier_projet(chemin: &Path) -> Result<(), String> {
    if chemin.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION_PROJET)) {
        Ok(())
    } else {
        Err(format!("path refused: {} is not a .projekt file", chemin.display()))
    }
}

/// Vérifie la cible d'un `save_project` donné avec un chemin : fichier `.projekt`, dossier parent
/// existant, et pas d'écrasement d'un autre fichier sans `overwrite`. `ouverts` : les fichiers du
/// projet ouvert (le projet courant, et le projet principal pendant une scène), qu'on peut réécrire.
pub fn verifier_cible_enregistrement(cible: &Path, ouverts: &[&Path], ecraser: bool) -> Result<(), String> {
    verifier_fichier_projet(cible)?;
    let dossier = match cible.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    if !dossier.is_dir() {
        return Err(format!("save refused: the folder {} does not exist", dossier.display()));
    }
    if cible.exists() && !ecraser && !ouverts.iter().any(|o| meme_fichier(cible, o)) {
        return Err(format!(
            "save refused: {} already exists and is not the open project (overwrite=true to overwrite it)",
            cible.display()
        ));
    }
    Ok(())
}

/// Vrai si les deux chemins désignent le même fichier (chemins canoniques quand ils existent).
fn meme_fichier(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// Serveur en marche et son pont, à traiter une fois par image.
pub struct Mcp {
    pub serveur: McpServer,
    pub pont: Bridge,
}

/// Début du message d'un port MCP déjà tenu par une autre instance de Projekt.
pub const PREFIXE_AUTRE_INSTANCE: &str = "une autre instance de Projekt utilise déjà le port MCP";

/// Démarre le serveur sur `127.0.0.1:port`, sans réveil particulier (voir [`lancer_avec_reveil`]).
pub fn lancer(port: u16) -> Result<Mcp, String> {
    lancer_avec_reveil(port, std::sync::Arc::new(|| {}))
}

/// Démarre le serveur sur `127.0.0.1:port`. `reveil` est appelé à chaque requête pour réveiller
/// l'interface, même réduite ou cachée. Un port occupé donne un message, pas une erreur fatale :
/// en général une autre instance de Projekt tient déjà le port, ce que le message dit, sur la
/// sortie standard comme dans la fenêtre (barre d'état).
pub fn lancer_avec_reveil(port: u16, reveil: projekt_mcp::Wakeup) -> Result<Mcp, String> {
    match start_with_wakeup(port, reveil) {
        Ok((serveur, pont)) => Ok(Mcp { serveur, pont }),
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            let texte = format!(
                "{PREFIXE_AUTRE_INSTANCE} 127.0.0.1:{port} (port occupé) : serveur MCP non démarré (PROJEKT_MCP_PORT change le port, --sans-mcp le désactive)"
            );
            println!("{texte}");
            Err(texte)
        }
        Err(e) => Err(format!("serveur MCP non démarré sur 127.0.0.1:{port} : {e}")),
    }
}

/// Hôte du serveur : le projet ouvert (et le projet principal quand une scène est chargée), le
/// moteur de rendu s'il existe, le composant affiché et l'instant d'évaluation. Sans moteur (pas
/// de GPU), les outils de rendu répondent par une erreur claire, et les modifications, l'annulation
/// et l'enregistrement restent disponibles.
pub struct HoteMcp<'a> {
    pub projet: &'a mut Projet,
    /// Projet principal mis de côté pendant une scène (voir `projet::poser_scene`).
    pub principal: &'a mut Option<Projet>,
    pub moteur: Option<&'a mut Engine>,
    /// Composant ouvert dans l'éditeur (`None` : racine).
    pub composant: Option<NodeId>,
    /// Temps de l'image en cours (secondes) : les lectures évaluent à cet instant, donc ne font
    /// pas avancer les nœuds temporels (rétroaction) au-delà de l'image.
    pub temps: f32,
    /// Mis à vrai par `ouvrir` : l'application doit réinitialiser le document affiché.
    pub projet_remplace: bool,
    /// Réglages des aperçus (mode, pause), absents hors de l'application (tests) : l'outil
    /// `set_preview_mode` répond alors par une erreur.
    pub reglages: Option<&'a mut ReglagesApercu>,
}

impl HoteMcp<'_> {
    fn etat_historique(&self, effectue: bool) -> HistoryResult {
        HistoryResult {
            done: effectue,
            can_undo: self.projet.history.can_undo(),
            can_redo: self.projet.history.can_redo(),
            revision: self.projet.history.graph().revision(),
        }
    }
}

/// Premier nœud `output.screen` du graphe : la sortie rendue par défaut.
fn sortie_par_defaut(graphe: &projekt_graph::Graph) -> Option<NodeId> {
    graphe.nodes().find(|n| n.kind == "output.screen").map(|n| n.id)
}

impl Host for HoteMcp<'_> {
    fn graph(&mut self) -> GraphState {
        GraphState {
            path: self.projet.chemin.clone(),
            graph: self.projet.history.graph().clone(),
            current_component: self.composant,
            can_undo: self.projet.history.can_undo(),
            can_redo: self.projet.history.can_redo(),
        }
    }

    fn apply(&mut self, commands: Vec<McpCommand>) -> Result<BatchResult, Vec<CommandError>> {
        self.projet.history.with_origin(Origin::Mcp, |h| apply_commands(h, commands))
    }

    fn errors(&mut self) -> ErrorReport {
        let Some(moteur) = self.moteur.as_deref_mut() else {
            return ErrorReport { errors: vec![], note: Some(SANS_GPU.into()) };
        };
        // Évaluation des nœuds comme à chaque image, pour que les erreurs soient à jour.
        let graphe = self.projet.history.graph();
        let ids: Vec<NodeId> = graphe.nodes().map(|n| n.id).collect();
        if let Err(e) = moteur.evaluate(graphe, self.temps, &ids) {
            return ErrorReport { errors: vec![], note: Some(e.to_string()) };
        }
        let errors = graphe
            .nodes()
            .filter_map(|n| {
                moteur.error(n.id).map(|m| NodeError {
                    node: n.id.0,
                    kind: n.kind.clone(),
                    name: n.name.clone(),
                    message: m.to_string(),
                })
            })
            .collect();
        ErrorReport { errors, note: None }
    }

    /// Image d'un nœud, évaluée au temps de la dernière image. Le temps est celui de l'image, et
    /// l'évaluation ne refait que les nœuds dont les entrées ont changé : un nœud aval qui ne mène
    /// à aucune sortie, ou un nœud de rétroaction déjà évalué dans l'image, n'avance donc pas d'un
    /// pas de plus.
    fn preview(&mut self, demande: PreviewRequest) -> Result<PreviewState, String> {
        let Some(reglages) = self.reglages.as_deref_mut() else {
            return Err("preview modes are not available in this instance".into());
        };
        if let Some(nom) = demande.mode {
            reglages.mode = ModeApercu::depuis_nom(&nom)
                .ok_or_else(|| format!("unknown preview mode \"{nom}\" (values: {})", ModeApercu::noms()))?;
        }
        if let Some(pause) = demande.pause {
            reglages.horloge.fixer_pause(pause, std::time::Instant::now());
        }
        Ok(PreviewState {
            mode: reglages.mode.nom().into(),
            modes: ModeApercu::TOUS.iter().map(|m| m.nom().into()).collect(),
            pause: reglages.horloge.en_pause(),
        })
    }

    fn snapshot(&mut self, noeud: Option<NodeId>, max_size: u32) -> Result<Vec<u8>, String> {
        let Some(moteur) = self.moteur.as_deref_mut() else { return Err(SANS_GPU.into()) };
        let graphe = self.projet.history.graph();
        let cible = match noeud {
            Some(n) if graphe.node(n).is_some() => n,
            Some(n) => return Err(format!("node {} not found", n.0)),
            None => sortie_par_defaut(graphe)
                .ok_or("the project has no output.screen node: give the node to look at (node)")?,
        };
        moteur.evaluate(graphe, self.temps, &[cible]).map_err(|e| e.to_string())?;
        if let Some(e) = moteur.error(cible) {
            return Err(format!("node in error: {e}"));
        }
        let image = moteur.read_rgba8(cible).map_err(|e| e.to_string())?;
        bounded_png(&image, max_size)
    }

    fn undo(&mut self, force: bool) -> Result<HistoryResult, String> {
        let effectue = undo_from_mcp(&mut self.projet.history, force)?;
        Ok(self.etat_historique(effectue))
    }

    fn redo(&mut self, force: bool) -> Result<HistoryResult, String> {
        let effectue = redo_from_mcp(&mut self.projet.history, force)?;
        Ok(self.etat_historique(effectue))
    }

    /// Valeurs lues dans le moteur, telles que la dernière image les a produites (aucune
    /// évaluation : les nœuds temporels ne bougent pas).
    fn channels(&mut self, noeuds: Option<Vec<NodeId>>) -> Result<Vec<NodeChannels>, String> {
        let Some(moteur) = self.moteur.as_deref() else { return Err(SANS_GPU.into()) };
        channels_report(self.projet.history.graph(), noeuds.as_deref(), |n| moteur.channels(n).to_vec())
    }

    /// Un chemin donné doit être un `.projekt` dans un dossier existant, et ne remplace pas un
    /// autre fichier sans `overwrite` (voir [`verifier_cible_enregistrement`]).
    fn save(&mut self, chemin: Option<PathBuf>, ecraser: bool) -> Result<PathBuf, String> {
        if let Some(cible) = &chemin {
            let ouverts: Vec<&Path> = [self.projet.chemin.as_deref(), self.principal.as_ref().and_then(|p| p.chemin.as_deref())]
                .into_iter()
                .flatten()
                .collect();
            verifier_cible_enregistrement(cible, &ouverts, ecraser)?;
        }
        enregistrer_document(&mut *self.projet, &mut *self.principal, chemin.as_deref())
    }

    /// Refusé si le fichier n'est pas un `.projekt`, ou si le projet courant a des modifications
    /// non enregistrées : l'ouverture ne doit jamais effacer un travail qui n'est que dans la copie
    /// de session.
    fn open(&mut self, chemin: PathBuf) -> Result<PathBuf, String> {
        verifier_fichier_projet(&chemin)?;
        if self.projet.modifie() || self.principal.as_ref().is_some_and(Projet::modifie) {
            return Err(
                "open refused: the current project has unsaved changes (save first with save_project)"
                    .into(),
            );
        }
        let projet = Projet::ouvrir(&chemin)?;
        *self.principal = None;
        *self.projet = projet;
        self.projet_remplace = true;
        Ok(chemin)
    }

    fn ableton(&mut self) -> Option<Value> {
        self.moteur.as_deref().and_then(Engine::ableton).map(etat_ableton)
    }

    /// Rendu à part (moteur neuf, voir `cli::rendre_cadrage`) : l'état visible ne bouge pas.
    fn snapshot_at(&mut self, demande: SnapshotRequest) -> Result<Vec<u8>, String> {
        let graphe = self.projet.history.graph();
        if let Some(n) = demande.node
            && graphe.node(n).is_none()
        {
            return Err(format!("node {} not found", n.0));
        }
        let dossier = self.projet.chemin.as_deref().and_then(Path::parent);
        let image = crate::cli::rendre_cadrage(graphe, demande.node, demande.instant, dossier)?;
        bounded_png(&image, demande.max_size)
    }

    /// Commande du transport d'un nœud `audio.player`, par le moteur visible (nœud évalué).
    fn transport(&mut self, demande: TransportRequest) -> Result<Value, String> {
        let Some(moteur) = self.moteur.as_deref_mut() else { return Err(SANS_GPU.into()) };
        let commande = demande.action.command();
        moteur.command(demande.node, commande, demande.position.unwrap_or(0.0))?;
        Ok(json!({ "node": demande.node.0, "action": commande, "position": demande.position }))
    }

    fn performance(&mut self) -> Result<Value, String> {
        let Some(moteur) = self.moteur.as_deref() else { return Err(SANS_GPU.into()) };
        Ok(crate::performance::rapport(self.projet.history.graph(), moteur))
    }

    fn examples_folder(&self) -> Option<PathBuf> {
        dossier_exemples_par_defaut()
    }
}

/// Variable qui indique le dossier des projets d'exemple (sinon, le dossier `examples` du dépôt,
/// quand l'application tourne depuis un dépôt).
pub const VARIABLE_EXEMPLES: &str = "PROJEKT_EXEMPLES";

/// Dossier des exemples : `PROJEKT_EXEMPLES`, ou `examples` à la racine du dépôt (dépôt de
/// développement). `None` si aucun n'existe.
pub fn dossier_exemples_par_defaut() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os(VARIABLE_EXEMPLES).map(PathBuf::from) {
        return d.is_dir().then_some(d);
    }
    let depot = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    depot.is_dir().then(|| depot.canonicalize().unwrap_or(depot))
}

const SANS_GPU: &str = "rendering unavailable: no GPU adapter";

/// Instantané Ableton (Projekt Link) lisible par un agent : tempo, position, slots présents.
pub fn etat_ableton(s: &LinkSnapshot) -> Value {
    let t = s.transport();
    let slots: Vec<Value> = (0..SLOTS as u8)
        .filter(|&i| s.present(i))
        .map(|i| {
            json!({
                "slot": i,
                "macros": (0..projekt_link::MACROS as u8).map(|m| s.macro_value(i, m)).collect::<Vec<f32>>(),
                "level_rms": s.level_rms(i),
                "level_peak": s.level_peak(i),
                "kind": s.slot(i).map(|x| x.kind.clone()).unwrap_or_default(),
            })
        })
        .collect();
    json!({
        "tempo": t.bpm,
        "playing": t.playing,
        "position": s.position(),
        "signature": [t.num, t.den],
        "slots": slots,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::{Command, Graph, History, ParamValue};
    use projekt_mcp::{McpNode, McpPort};

    fn projet_vide() -> (Projet, Option<Projet>) {
        (Projet::depuis_graphe(Graph::new(), None), None)
    }

    fn hote<'a>(p: &'a mut Projet, principal: &'a mut Option<Projet>) -> HoteMcp<'a> {
        HoteMcp { projet: p, principal, moteur: None, composant: None, temps: 0.0, projet_remplace: false, reglages: None }
    }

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
        let (mut p, mut principal) = projet_vide();
        let mut h = hote(&mut p, &mut principal);
        let commandes = vec![
            McpCommand::AddNode {
                kind: "texture.color".into(),
                position: [0.0, 0.0],
                name: None,
                ref_: Some("c".into()),
                params: Default::default(),
            },
            McpCommand::AddNode {
                kind: "output.screen".into(),
                position: [240.0, 0.0],
                name: None,
                ref_: Some("s".into()),
                params: Default::default(),
            },
            McpCommand::Connect {
                from: McpPort { node: McpNode::Ref("c".into()), port: "output".into() },
                to: McpPort { node: McpNode::Ref("s".into()), port: "input".into() },
            },
        ];
        let r = h.apply(commandes).expect("lot valide");
        assert_eq!(r.created_ids.len(), 2);
        assert_eq!(h.graph().graph.nodes().count(), 2);
        let annule = h.undo(false).unwrap();
        assert!(annule.done && annule.can_redo && !annule.can_undo);
        assert_eq!(h.graph().graph.nodes().count(), 0, "un seul undo annule le lot entier");
        assert!(!h.undo(false).unwrap().done, "rien à annuler");
        assert!(h.redo(false).unwrap().done);
        assert_eq!(h.graph().graph.nodes().count(), 2);
    }

    #[test]
    fn annuler_refuse_un_geste_de_l_utilisateur_sauf_avec_force() {
        let (mut p, mut principal) = projet_vide();
        // Un déplacement fait à l'écran (origine utilisateur), puis un lot du MCP.
        p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
        let id = p.history.graph().nodes().next().unwrap().id;
        p.history.apply(Command::MoveNode { node: id, position: [50.0, 60.0] }).unwrap();
        let mut h = hote(&mut p, &mut principal);
        let refus = h.undo(false).unwrap_err();
        assert!(refus.contains("user") && refus.contains("force=true"), "{refus}");
        assert_eq!(h.graph().graph.node(id).unwrap().position, [50.0, 60.0], "rien n'a été annulé");
        let r = h.undo(true).unwrap();
        assert!(r.done);
        assert_eq!(h.graph().graph.node(id).unwrap().position, [0.0, 0.0]);
    }

    #[test]
    fn annuler_annule_une_modification_du_mcp_sans_force() {
        let (mut p, mut principal) = projet_vide();
        p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
        let mut h = hote(&mut p, &mut principal);
        let r = h.apply(vec![McpCommand::AddNode {
            kind: "texture.color".into(),
            position: [0.0, 0.0],
            name: None,
            ref_: None,
            params: Default::default(),
        }]);
        assert!(r.is_ok());
        assert_eq!(h.graph().graph.nodes().count(), 2);
        assert!(h.undo(false).unwrap().done, "la dernière modification vient du MCP");
        assert_eq!(h.graph().graph.nodes().count(), 1, "seule la modification du MCP est annulée");
    }

    #[test]
    fn une_commande_invalide_n_modifie_rien() {
        let (mut p, mut principal) = projet_vide();
        let mut h = hote(&mut p, &mut principal);
        let r = h.apply(vec![McpCommand::AddNode {
            kind: "n.inexistant".into(),
            position: [0.0, 0.0],
            name: None,
            ref_: None,
            params: Default::default(),
        }]);
        assert!(r.is_err());
        assert_eq!(h.graph().graph.nodes().count(), 0);
        assert!(!h.graph().can_undo);
    }

    #[test]
    fn sans_gpu_les_outils_de_rendu_repondent_clairement() {
        let (mut p, mut principal) = projet_vide();
        let mut h = hote(&mut p, &mut principal);
        assert!(h.snapshot(None, 64).is_err());
        assert!(h.errors().note.is_some());
        assert!(h.channels(None).is_err());
        assert!(h.ableton().is_none());
    }

    #[test]
    fn la_valeur_d_un_parametre_passe_par_history() {
        let mut history = History::new(Graph::new());
        history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
        let id = history.graph().nodes().next().unwrap().id;
        let mut p = Projet::depuis_graphe(history.graph().clone(), None);
        p.history = history;
        let mut principal = None;
        let mut h = hote(&mut p, &mut principal);
        let r = h.apply(vec![McpCommand::SetParam {
            node: McpNode::Id(id.0),
            param: "color".into(),
            value: json!([0.0, 1.0, 0.0, 1.0]),
        }]);
        assert!(r.is_ok(), "{r:?}");
        let v = h.graph().graph.node(id).unwrap().params.get("color").cloned();
        assert!(matches!(v, Some(ParamValue::Color(_))), "{v:?}");
    }

    fn dossier_mcp(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-mcp-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn save_project_refuse_un_fichier_qui_n_est_pas_un_projekt() {
        let d = dossier_mcp("extension");
        let (mut p, mut principal) = projet_vide();
        let mut h = hote(&mut p, &mut principal);
        let cible = d.join("note.txt");
        let refus = h.save(Some(cible.clone()), true).unwrap_err();
        assert!(refus.contains(".projekt"), "{refus}");
        assert!(!cible.exists(), "rien n'a été écrit");
        assert!(h.save(Some(d.join("sans-extension")), false).is_err());
        assert!(h.save(Some(d.join("MAJ.PROJEKT")), false).is_ok(), "l'extension ne tient pas compte de la casse");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn save_project_refuse_un_dossier_parent_inexistant() {
        let d = dossier_mcp("parent");
        let (mut p, mut principal) = projet_vide();
        let mut h = hote(&mut p, &mut principal);
        let dossier = d.join("absent");
        let refus = h.save(Some(dossier.join("a.projekt")), false).unwrap_err();
        assert!(refus.contains("does not exist"), "{refus}");
        assert!(!dossier.exists(), "le dossier n'est pas créé");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn save_project_n_ecrase_un_autre_fichier_que_avec_ecraser() {
        let d = dossier_mcp("ecraser");
        let autre = d.join("autre.projekt");
        Projet::vide().enregistrer_sous(&autre).unwrap();
        let octets = std::fs::read(&autre).unwrap();
        let (mut p, mut principal) = projet_vide();
        p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
        let mut h = hote(&mut p, &mut principal);
        let refus = h.save(Some(autre.clone()), false).unwrap_err();
        assert!(refus.contains("overwrite=true"), "{refus}");
        assert_eq!(std::fs::read(&autre).unwrap(), octets, "le fichier existant est intact");
        assert_eq!(h.save(Some(autre.clone()), true).unwrap(), autre);
        assert_ne!(std::fs::read(&autre).unwrap(), octets, "écrasé avec ecraser=true");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn save_project_reecrit_le_projet_ouvert_sans_ecraser() {
        let d = dossier_mcp("ouvert");
        let courant = d.join("courant.projekt");
        let (mut p, mut principal) = projet_vide();
        let mut h = hote(&mut p, &mut principal);
        h.save(Some(courant.clone()), false).unwrap();
        assert_eq!(h.save(Some(courant.clone()), false).unwrap(), courant, "le projet ouvert se réécrit");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn open_project_refuse_un_fichier_qui_n_est_pas_un_projekt() {
        let d = dossier_mcp("ouvrir-extension");
        let fichier = d.join("donnees.json");
        Projet::vide().enregistrer_sous(&d.join("ok.projekt")).unwrap();
        std::fs::copy(d.join("ok.projekt"), &fichier).unwrap();
        let (mut p, mut principal) = projet_vide();
        let mut h = hote(&mut p, &mut principal);
        let refus = h.open(fichier).unwrap_err();
        assert!(refus.contains(".projekt"), "{refus}");
        assert!(!h.projet_remplace, "le projet courant est intact");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn une_ouverture_refusee_si_le_projet_courant_est_modifie() {
        let d = std::env::temp_dir().join(format!("projekt-mcp-ouvrir-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let fichier = d.join("autre.projekt");
        Projet::vide().enregistrer_sous(&fichier).unwrap();
        let (mut p, mut principal) = projet_vide();
        p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
        let mut h = hote(&mut p, &mut principal);
        assert!(h.open(fichier.clone()).is_err(), "modifié : refusé");
        assert!(!h.projet_remplace);
        h.save(Some(d.join("courant.projekt")), false).unwrap();
        assert_eq!(h.open(fichier.clone()).unwrap(), fichier);
        assert!(h.projet_remplace);
        assert_eq!(h.graph().graph.nodes().count(), 0, "le projet ouvert a remplacé le courant");
        let _ = std::fs::remove_dir_all(d);
    }
}
