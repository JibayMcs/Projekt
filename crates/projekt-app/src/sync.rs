//! Synchronisation entre le graphe de projekt-graph et l'éditeur egui-snarl.
//!
//! Sens graphe vers éditeur : [`Miroir::reconcilier`] fait coïncider le `Snarl` avec le
//! graphe (nœuds, positions, liens). Sens éditeur vers graphe : l'éditeur ne modifie jamais
//! le graphe, il construit des [`Command`] (fonctions de ce module) qu'il applique par
//! l'[`History`], exactement comme le fera le MCP. Aucune dépendance à une fenêtre.

use std::collections::{BTreeSet, HashMap};

use egui::pos2;
use egui_snarl::{InPinId, NodeId as SNode, OutPinId, Snarl};
use projekt_graph::{Command, CommentId, Commentaire, GenreCommentaire, Graph, History, Link, NodeId, ParamValue};

/// Écart de position (en unités de graphe) en dessous duquel on ne génère pas de `MoveNode`.
const SEUIL_DEPLACEMENT: f32 = 0.01;

/// Rapport entre le repère interne de l'éditeur (egui-snarl) et celui du graphe. L'éditeur
/// dessine en mode « texte net » (`crisp_magnified_text`) : style et nœuds sont mis à cette
/// échelle (le maximum du zoom), puis la scène est réduite. Les positions de nœuds de l'éditeur
/// valent donc `ECHELLE_EDITEUR` fois celles du graphe ; la vue exposée à l'application
/// (`Vue::transform`) absorbe ce facteur : elle va du repère du graphe à l'écran.
pub const ECHELLE_EDITEUR: f32 = 3.0;

/// Position d'un nœud du graphe dans le repère de l'éditeur.
fn vers_editeur(p: [f32; 2]) -> egui::Pos2 {
    pos2(p[0] * ECHELLE_EDITEUR, p[1] * ECHELLE_EDITEUR)
}

/// Le `Snarl` affiché et la correspondance des identifiants.
#[derive(Default)]
pub struct Miroir {
    pub snarl: Snarl<NodeId>,
    ids: HashMap<NodeId, SNode>,
    revision: Option<u64>,
    /// Identifiant du graphe (changement de projet) : force une reconstruction.
    pub generation: u64,
    generation_vue: u64,
    /// Composant affiché (`None` : la racine du projet). Seuls ses nœuds sont dans le Snarl.
    niveau: Option<NodeId>,
}

impl Miroir {
    pub fn nouveau() -> Self {
        Self::default()
    }

    /// Demande une reconstruction complète au prochain passage (nouveau projet ouvert).
    pub fn reinitialiser(&mut self) {
        self.generation += 1;
    }

    /// Composant affiché (`None` : racine).
    pub fn niveau(&self) -> Option<NodeId> {
        self.niveau
    }

    /// Affiche le composant `niveau` (`None` : la racine) : reconstruction au prochain passage.
    pub fn set_niveau(&mut self, niveau: Option<NodeId>) {
        if self.niveau != niveau {
            self.niveau = niveau;
            self.generation += 1;
        }
    }

    pub fn snarl_id(&self, n: NodeId) -> Option<SNode> {
        self.ids.get(&n).copied()
    }

    /// Fait coïncider le Snarl avec le graphe. Sans effet si la révision n'a pas changé.
    pub fn reconcilier(&mut self, graphe: &Graph) {
        if self.generation != self.generation_vue {
            self.snarl = Snarl::new();
            self.ids.clear();
            self.revision = None;
            self.generation_vue = self.generation;
        }
        if self.revision == Some(graphe.revision()) {
            return;
        }
        self.revision = Some(graphe.revision());
        // Composant affiché disparu (annulation, suppression) : retour au plus proche ancêtre.
        if let Some(c) = self.niveau
            && !graphe.est_composant(c)
        {
            self.niveau = None;
            self.snarl = Snarl::new();
            self.ids.clear();
        }
        let niveau = self.niveau;

        let a_retirer: Vec<NodeId> =
            self.ids.keys().filter(|n| graphe.node(**n).is_none_or(|x| x.parent != niveau)).copied().collect();
        for n in a_retirer {
            if let Some(s) = self.ids.remove(&n) {
                self.snarl.remove_node(s);
            }
        }
        for n in graphe.enfants(niveau) {
            let pos = vers_editeur(n.position);
            match self.ids.get(&n.id) {
                Some(s) => {
                    if let Some(info) = self.snarl.get_node_info_mut(*s)
                        && (info.pos - pos).abs().max_elem() > SEUIL_DEPLACEMENT * ECHELLE_EDITEUR
                    {
                        info.pos = pos;
                    }
                }
                None => {
                    let s = self.snarl.insert_node(pos, n.id);
                    self.ids.insert(n.id, s);
                }
            }
        }

        // Liens souhaités : (sortie snarl, entrée snarl).
        let voulus: BTreeSet<(OutPinId, InPinId)> =
            graphe.links().filter_map(|l| self.lien_vers_snarl(graphe, l)).collect();
        let actuels: Vec<(OutPinId, InPinId)> = self.snarl.wires().collect();
        for (o, i) in actuels {
            if !voulus.contains(&(o, i)) {
                self.snarl.disconnect(o, i);
            }
        }
        for (o, i) in voulus {
            self.snarl.connect(o, i);
        }
    }

    fn lien_vers_snarl(&self, g: &Graph, l: &Link) -> Option<(OutPinId, InPinId)> {
        let from = self.ids.get(&l.from.node)?;
        let to = self.ids.get(&l.to.node)?;
        let sortie = index_sortie(g, l.from.node, &l.from.port)?;
        let entree = index_entree(g, l.to.node, &l.to.port)?;
        Some((OutPinId { node: *from, output: sortie }, InPinId { node: *to, input: entree }))
    }

    /// Nœuds dont la position dans l'éditeur diffère de celle du graphe (glisser en cours).
    pub fn deplacements(&self, graphe: &Graph) -> Vec<(NodeId, [f32; 2])> {
        self.ids
            .iter()
            .filter_map(|(n, s)| {
                let info = self.snarl.get_node_info(*s)?;
                let g = graphe.node(*n)?;
                let nouvelle = [info.pos.x / ECHELLE_EDITEUR, info.pos.y / ECHELLE_EDITEUR];
                let ecart = (nouvelle[0] - g.position[0]).abs().max((nouvelle[1] - g.position[1]).abs());
                (ecart > SEUIL_DEPLACEMENT && nouvelle.iter().all(|c| c.is_finite())).then_some((*n, nouvelle))
            })
            .collect()
    }
}

pub fn index_sortie(g: &Graph, n: NodeId, port: &str) -> Option<usize> {
    g.sorties_de(n).iter().position(|p| p.nom == port)
}

pub fn index_entree(g: &Graph, n: NodeId, port: &str) -> Option<usize> {
    g.entrees_de(n).iter().position(|p| p.nom == port)
}

pub fn nom_sortie(g: &Graph, n: NodeId, index: usize) -> Option<String> {
    g.sorties_de(n).get(index).map(|p| p.nom.clone())
}

pub fn nom_entree(g: &Graph, n: NodeId, index: usize) -> Option<String> {
    g.entrees_de(n).get(index).map(|p| p.nom.clone())
}

// ---------------------------------------------------------------------------
// Éditeur vers commandes
// ---------------------------------------------------------------------------

/// Lien d'une sortie vers une entrée : remplace le lien existant de l'entrée, s'il y en a un.
pub fn commande_relier(g: &Graph, de: (NodeId, &str), vers: (NodeId, &str)) -> Command {
    let from = (de.0, de.1.to_string());
    let to = (vers.0, vers.1.to_string());
    let existant: Option<&Link> = g.links().find(|l| l.to.node == vers.0 && l.to.port == vers.1);
    match existant {
        Some(l) if l.from.node == de.0 && l.from.port == de.1 => Command::Batch(vec![]),
        Some(l) => Command::Batch(vec![
            Command::Disconnect { from: (l.from.node, l.from.port.clone()), to: to.clone() },
            Command::Connect { from, to },
        ]),
        None => Command::Connect { from, to },
    }
}

pub fn commande_delier(l: &Link) -> Command {
    Command::Disconnect { from: (l.from.node, l.from.port.clone()), to: (l.to.node, l.to.port.clone()) }
}

/// Retire tous les liens qui arrivent sur une entrée.
pub fn commande_vider_entree(g: &Graph, n: NodeId, port: &str) -> Command {
    Command::Batch(g.links().filter(|l| l.to.node == n && l.to.port == port).map(commande_delier).collect())
}

/// Retire tous les liens qui partent d'une sortie.
pub fn commande_vider_sortie(g: &Graph, n: NodeId, port: &str) -> Command {
    Command::Batch(g.links().filter(|l| l.from.node == n && l.from.port == port).map(commande_delier).collect())
}

/// Supprime un ensemble de nœuds en une seule entrée d'historique.
pub fn commande_supprimer(noeuds: &[NodeId]) -> Command {
    Command::Batch(noeuds.iter().map(|n| Command::RemoveNode { node: *n }).collect())
}

/// Applique une commande ; une commande vide ne laisse pas d'entrée d'historique.
/// `geste` regroupe les commandes d'un même geste continu (curseur, glisser) en une entrée.
pub fn appliquer(h: &mut History, cmd: Command, geste: Option<&str>) -> Result<Option<NodeId>, String> {
    if matches!(&cmd, Command::Batch(v) if v.is_empty()) {
        return Ok(None);
    }
    let r = match geste {
        Some(k) => h.apply_with_key(cmd, k),
        None => h.apply(cmd),
    };
    r.map(|a| a.created).map_err(|e| e.to_string())
}

/// Règle un paramètre (une seule entrée d'historique par geste).
pub fn regler(h: &mut History, node: NodeId, param: &str, valeur: ParamValue, geste: u64) -> Result<(), String> {
    let cle = format!("param:{}:{param}:{geste}", node.0);
    appliquer(h, Command::SetParam { node, param: param.into(), value: valeur }, Some(&cle)).map(|_| ())
}

/// Reporte dans le graphe les déplacements faits dans l'éditeur : UN lot par geste (tous les
/// nœuds déplacés ensemble forment une seule entrée d'historique). `groupe` est une sélection
/// que l'éditeur ne déplace pas lui-même (Ctrl+A) : si l'un de ses nœuds bouge, les autres
/// suivent du même écart.
pub fn appliquer_deplacements(h: &mut History, miroir: &Miroir, geste: u64, groupe: &[NodeId]) -> Result<(), String> {
    let mut deplaces = miroir.deplacements(h.graph());
    if let Some((n, pos)) = deplaces.iter().find(|(n, _)| groupe.contains(n)).copied() {
        let avant = h.graph().node(n).map_or(pos, |x| x.position);
        let (dx, dy) = (pos[0] - avant[0], pos[1] - avant[1]);
        for m in groupe {
            if deplaces.iter().any(|(d, _)| d == m) {
                continue;
            }
            if let Some(x) = h.graph().node(*m) {
                deplaces.push((*m, [x.position[0] + dx, x.position[1] + dy]));
            }
        }
    }
    let cmds: Vec<Command> = deplaces.into_iter().map(|(node, position)| Command::MoveNode { node, position }).collect();
    appliquer(h, Command::Batch(cmds), Some(&format!("move:{geste}"))).map(|_| ())
}

/// Largeur et hauteur estimées d'un nœud (repère du graphe), pour cadrer et encadrer.
pub const TAILLE_NOEUD: [f32; 2] = [200.0, 130.0];

/// Rectangle (min, max) qui contient les nœuds donnés, d'après leur taille estimée.
pub fn boite_noeuds(g: &Graph, ids: &[NodeId]) -> Option<([f32; 2], [f32; 2])> {
    let mut boite: Option<([f32; 2], [f32; 2])> = None;
    for n in ids.iter().filter_map(|i| g.node(*i)) {
        let (a, b) = (n.position, [n.position[0] + TAILLE_NOEUD[0], n.position[1] + TAILLE_NOEUD[1]]);
        boite = Some(match boite {
            None => (a, b),
            Some((m, x)) => ([m[0].min(a[0]), m[1].min(a[1])], [x[0].max(b[0]), x[1].max(b[1])]),
        });
    }
    boite
}

/// Nœuds dont la position (coin haut gauche) est dans le cadre : ceux qu'il regroupe.
pub fn noeuds_dans_cadre(g: &Graph, cadre: &Commentaire) -> Vec<NodeId> {
    g.enfants(cadre.parent)
        .filter(|n| {
            (cadre.position[0]..=cadre.position[0] + cadre.taille[0]).contains(&n.position[0])
                && (cadre.position[1]..=cadre.position[1] + cadre.taille[1]).contains(&n.position[1])
        })
        .map(|n| n.id)
        .collect()
}

/// Cadre nommé autour des nœuds donnés (marge de 30, bandeau de titre au-dessus).
pub fn commande_encadrer(g: &Graph, ids: &[NodeId], titre: &str) -> Option<Command> {
    let (min, max) = boite_noeuds(g, ids)?;
    let mut c = Commentaire::nouveau(
        GenreCommentaire::Cadre,
        [min[0] - 30.0, min[1] - 60.0],
        [max[0] - min[0] + 60.0, max[1] - min[1] + 90.0],
    );
    c.titre = titre.into();
    c.parent = ids.first().and_then(|n| g.parent_de(*n));
    Some(Command::AddComment { commentaire: c })
}

/// Déplace un cadre de `delta` avec les nœuds qu'il regroupe : un seul lot.
pub fn commande_deplacer_cadre(g: &Graph, id: CommentId, noeuds: &[NodeId], delta: [f32; 2]) -> Option<Command> {
    let mut c = g.commentaire(id)?.clone();
    c.position = [c.position[0] + delta[0], c.position[1] + delta[1]];
    let mut cmds = vec![Command::UpdateComment { commentaire: c }];
    for n in noeuds.iter().filter_map(|n| g.node(*n)) {
        cmds.push(Command::MoveNode { node: n.id, position: [n.position[0] + delta[0], n.position[1] + delta[1]] });
    }
    Some(Command::Batch(cmds))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ajout(h: &mut History, kind: &str, x: f32) -> NodeId {
        appliquer(h, Command::AddNode { kind: kind.into(), position: [x, 0.0], nom: None }, None).unwrap().unwrap()
    }

    #[test]
    fn le_miroir_suit_le_graphe() {
        let mut h = History::new(Graph::new());
        let b = ajout(&mut h, "texture.bruit", 0.0);
        let m = ajout(&mut h, "texture.mix", 200.0);
        { let c = commande_relier(h.graph(), (b, "sortie"), (m, "a")); appliquer(&mut h, c, None) }.unwrap();
        let mut mi = Miroir::nouveau();
        mi.reconcilier(h.graph());
        assert_eq!(mi.snarl.node_ids().count(), 2);
        let wires: Vec<_> = mi.snarl.wires().collect();
        assert_eq!(wires.len(), 1);
        assert_eq!(wires[0].1.input, 0); // entrée « a »

        // Annulation de la liaison, puis du dernier nœud : le miroir suit.
        h.undo().unwrap();
        mi.reconcilier(h.graph());
        assert_eq!(mi.snarl.wires().count(), 0);
        h.undo().unwrap();
        mi.reconcilier(h.graph());
        assert_eq!(mi.snarl.node_ids().count(), 1);
        h.redo().unwrap();
        mi.reconcilier(h.graph());
        assert_eq!(mi.snarl.node_ids().count(), 2);
    }

    #[test]
    fn le_miroir_n_affiche_que_le_composant_ouvert() {
        let mut h = History::new(Graph::new());
        let b = ajout(&mut h, "texture.bruit", 0.0);
        let m = ajout(&mut h, "texture.mix", 200.0);
        let s = ajout(&mut h, "sortie.ecran", 400.0);
        { let c = commande_relier(h.graph(), (b, "sortie"), (m, "a")); appliquer(&mut h, c, None) }.unwrap();
        { let c = commande_relier(h.graph(), (m, "sortie"), (s, "entree")); appliquer(&mut h, c, None) }.unwrap();
        let comp = appliquer(&mut h, Command::Group { nodes: vec![m], nom: None }, None).unwrap().unwrap();
        let mut mi = Miroir::nouveau();
        mi.reconcilier(h.graph());
        // Racine : bruit, composant, sortie ; les liens passent par les ports du composant.
        assert_eq!(mi.snarl.node_ids().count(), 3);
        assert_eq!(mi.snarl.wires().count(), 2);
        // Dans le composant : mix et ses deux ports, deux liens internes.
        mi.set_niveau(Some(comp));
        mi.reconcilier(h.graph());
        assert_eq!(mi.snarl.node_ids().count(), 3);
        assert_eq!(mi.snarl.wires().count(), 2);
        assert!(mi.snarl_id(m).is_some() && mi.snarl_id(b).is_none());
        // Le composant disparaît (annulation) : retour à la racine.
        h.undo().unwrap();
        mi.reconcilier(h.graph());
        assert_eq!(mi.niveau(), None);
        assert_eq!(mi.snarl.node_ids().count(), 3);
    }

    #[test]
    fn relier_une_entree_occupee_remplace_le_lien_en_une_entree_d_historique() {
        let mut h = History::new(Graph::new());
        let b1 = ajout(&mut h, "texture.bruit", 0.0);
        let b2 = ajout(&mut h, "texture.bruit", 0.0);
        let m = ajout(&mut h, "texture.mix", 0.0);
        { let c = commande_relier(h.graph(), (b1, "sortie"), (m, "a")); appliquer(&mut h, c, None) }.unwrap();
        { let c = commande_relier(h.graph(), (b2, "sortie"), (m, "a")); appliquer(&mut h, c, None) }.unwrap();
        let l: Vec<_> = h.graph().links().collect();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].from.node, b2);
        h.undo().unwrap();
        assert_eq!(h.graph().links().next().unwrap().from.node, b1);
        // Relier à l'identique ne fait rien.
        let rev = h.graph().revision();
        { let c = commande_relier(h.graph(), (b1, "sortie"), (m, "a")); appliquer(&mut h, c, None) }.unwrap();
        assert_eq!(h.graph().revision(), rev);
    }

    #[test]
    fn un_lien_de_types_incompatibles_est_refuse_par_le_graphe() {
        let mut h = History::new(Graph::new());
        let lfo = ajout(&mut h, "valeur.lfo", 0.0);
        let m = ajout(&mut h, "texture.mix", 0.0);
        assert!({ let c = commande_relier(h.graph(), (lfo, "sortie"), (m, "a")); appliquer(&mut h, c, None) }.is_err());
    }

    #[test]
    fn un_deplacement_de_l_editeur_devient_un_move_node_unique_par_geste() {
        let mut h = History::new(Graph::new());
        let n = ajout(&mut h, "texture.bruit", 10.0);
        let mut mi = Miroir::nouveau();
        mi.reconcilier(h.graph());
        let s = mi.snarl_id(n).unwrap();
        for x in [20.0, 35.0, 50.0] {
            mi.snarl.get_node_info_mut(s).unwrap().pos = vers_editeur([x, 7.0]);
            appliquer_deplacements(&mut h, &mi, 1, &[]).unwrap();
        }
        assert_eq!(h.graph().node(n).unwrap().position, [50.0, 7.0]);
        h.undo().unwrap();
        assert_eq!(h.graph().node(n).unwrap().position, [10.0, 0.0]);
        // Rien à reporter quand éditeur et graphe coïncident.
        mi.reconcilier(h.graph());
        assert!(mi.deplacements(h.graph()).is_empty());
    }

    #[test]
    fn un_curseur_tire_est_une_seule_entree_d_historique() {
        let mut h = History::new(Graph::new());
        let n = ajout(&mut h, "texture.mix", 0.0);
        for (i, v) in [0.1, 0.2, 0.3, 0.4].into_iter().enumerate() {
            let _ = i;
            regler(&mut h, n, "facteur", ParamValue::Float(v), 7).unwrap();
        }
        assert_eq!(h.graph().node(n).unwrap().params["facteur"], ParamValue::Float(0.4));
        h.undo().unwrap();
        assert_eq!(h.graph().node(n).unwrap().params["facteur"], ParamValue::Float(0.5));
        h.redo().unwrap();
        assert_eq!(h.graph().node(n).unwrap().params["facteur"], ParamValue::Float(0.4));
        // Un nouveau geste est une nouvelle entrée.
        regler(&mut h, n, "facteur", ParamValue::Float(0.9), 8).unwrap();
        h.undo().unwrap();
        assert_eq!(h.graph().node(n).unwrap().params["facteur"], ParamValue::Float(0.4));
    }

    #[test]
    fn supprimer_plusieurs_noeuds_s_annule_d_un_coup() {
        let mut h = History::new(Graph::new());
        let a = ajout(&mut h, "texture.bruit", 0.0);
        let b = ajout(&mut h, "texture.mix", 0.0);
        { let c = commande_relier(h.graph(), (a, "sortie"), (b, "a")); appliquer(&mut h, c, None) }.unwrap();
        appliquer(&mut h, commande_supprimer(&[a, b]), None).unwrap();
        assert_eq!(h.graph().nodes().count(), 0);
        h.undo().unwrap();
        assert_eq!(h.graph().nodes().count(), 2);
        assert_eq!(h.graph().links().count(), 1);
    }

    #[test]
    fn vider_une_entree_retire_ses_liens() {
        let mut h = History::new(Graph::new());
        let a = ajout(&mut h, "texture.bruit", 0.0);
        let b = ajout(&mut h, "texture.mix", 0.0);
        { let c = commande_relier(h.graph(), (a, "sortie"), (b, "a")); appliquer(&mut h, c, None) }.unwrap();
        { let c = commande_vider_entree(h.graph(), b, "a"); appliquer(&mut h, c, None) }.unwrap();
        assert_eq!(h.graph().links().count(), 0);
        // Vide : pas d'entrée d'historique en plus.
        let rev = h.graph().revision();
        { let c = commande_vider_entree(h.graph(), b, "a"); appliquer(&mut h, c, None) }.unwrap();
        assert_eq!(h.graph().revision(), rev);
    }

    #[test]
    fn deplacer_un_groupe_est_une_seule_entree_d_historique() {
        let mut h = History::new(Graph::new());
        let (a, b, c) = (ajout(&mut h, "texture.bruit", 0.0), ajout(&mut h, "texture.bruit", 100.0), ajout(&mut h, "texture.bruit", 200.0));
        let mut mi = Miroir::nouveau();
        mi.reconcilier(h.graph());
        for dx in [10.0, 25.0, 40.0] {
            for (n, x0) in [(a, 0.0), (b, 100.0)] {
                mi.snarl.get_node_info_mut(mi.snarl_id(n).unwrap()).unwrap().pos = vers_editeur([x0 + dx, 0.0]);
            }
            appliquer_deplacements(&mut h, &mi, 3, &[]).unwrap();
        }
        assert_eq!(h.graph().node(a).unwrap().position, [40.0, 0.0]);
        assert_eq!(h.graph().node(b).unwrap().position, [140.0, 0.0]);
        assert_eq!(h.graph().node(c).unwrap().position, [200.0, 0.0]);
        h.undo().unwrap();
        assert_eq!(h.graph().node(a).unwrap().position, [0.0, 0.0]);
        assert_eq!(h.graph().node(b).unwrap().position, [100.0, 0.0]);
        // Les trois ajouts restent annulables un à un : le déplacement n'en a laissé qu'une entrée.
        h.undo().unwrap();
        assert_eq!(h.graph().nodes().count(), 2);
    }

    #[test]
    fn une_selection_manuelle_suit_le_noeud_deplace() {
        let mut h = History::new(Graph::new());
        let (a, b) = (ajout(&mut h, "texture.bruit", 0.0), ajout(&mut h, "texture.bruit", 100.0));
        let mut mi = Miroir::nouveau();
        mi.reconcilier(h.graph());
        mi.snarl.get_node_info_mut(mi.snarl_id(a).unwrap()).unwrap().pos = vers_editeur([30.0, 5.0]);
        appliquer_deplacements(&mut h, &mi, 1, &[a, b]).unwrap();
        assert_eq!(h.graph().node(b).unwrap().position, [130.0, 5.0]);
        h.undo().unwrap();
        assert_eq!(h.graph().node(b).unwrap().position, [100.0, 0.0]);
    }

    #[test]
    fn un_cadre_regroupe_et_deplace_ses_noeuds_en_un_pas() {
        let mut h = History::new(Graph::new());
        let a = ajout(&mut h, "texture.bruit", 0.0);
        let b = ajout(&mut h, "texture.bruit", 100.0);
        let dehors = ajout(&mut h, "texture.bruit", 2000.0);
        let c = commande_encadrer(h.graph(), &[a, b], "Sources").unwrap();
        appliquer(&mut h, c, None).unwrap();
        let cadre = h.graph().commentaires().next().unwrap().clone();
        assert_eq!(cadre.titre, "Sources");
        let dedans = noeuds_dans_cadre(h.graph(), &cadre);
        assert_eq!(dedans, vec![a, b]);
        let cmd = commande_deplacer_cadre(h.graph(), cadre.id, &dedans, [50.0, 10.0]).unwrap();
        appliquer(&mut h, cmd, None).unwrap();
        assert_eq!(h.graph().node(a).unwrap().position, [50.0, 10.0]);
        assert_eq!(h.graph().node(dehors).unwrap().position, [2000.0, 0.0]);
        assert_eq!(h.graph().commentaire(cadre.id).unwrap().position[0], cadre.position[0] + 50.0);
        h.undo().unwrap();
        assert_eq!(h.graph().node(a).unwrap().position, [0.0, 0.0]);
        assert_eq!(h.graph().commentaire(cadre.id).unwrap().position, cadre.position);
    }
}
