//! Synchronisation entre le graphe de projekt-graph et l'éditeur egui-snarl.
//!
//! Sens graphe vers éditeur : [`Miroir::reconcilier`] fait coïncider le `Snarl` avec le
//! graphe (nœuds, positions, liens). Sens éditeur vers graphe : l'éditeur ne modifie jamais
//! le graphe, il construit des [`Command`] (fonctions de ce module) qu'il applique par
//! l'[`History`], exactement comme le fera le MCP. Aucune dépendance à une fenêtre.

use std::collections::{BTreeSet, HashMap};

use egui::pos2;
use egui_snarl::{InPinId, NodeId as SNode, OutPinId, Snarl};
use projekt_graph::{Command, Graph, History, Link, NodeId, ParamValue, PortRef, registry};

/// Écart de position (en unités de graphe) en dessous duquel on ne génère pas de `MoveNode`.
const SEUIL_DEPLACEMENT: f32 = 0.01;

/// Le `Snarl` affiché et la correspondance des identifiants.
#[derive(Default)]
pub struct Miroir {
    pub snarl: Snarl<NodeId>,
    ids: HashMap<NodeId, SNode>,
    revision: Option<u64>,
    /// Identifiant du graphe (changement de projet) : force une reconstruction.
    pub generation: u64,
    generation_vue: u64,
}

impl Miroir {
    pub fn nouveau() -> Self {
        Self::default()
    }

    /// Demande une reconstruction complète au prochain passage (nouveau projet ouvert).
    pub fn reinitialiser(&mut self) {
        self.generation += 1;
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

        let a_retirer: Vec<NodeId> = self.ids.keys().filter(|n| graphe.node(**n).is_none()).copied().collect();
        for n in a_retirer {
            if let Some(s) = self.ids.remove(&n) {
                self.snarl.remove_node(s);
            }
        }
        for n in graphe.nodes() {
            let pos = pos2(n.position[0], n.position[1]);
            match self.ids.get(&n.id) {
                Some(s) => {
                    if let Some(info) = self.snarl.get_node_info_mut(*s)
                        && (info.pos - pos).abs().max_elem() > SEUIL_DEPLACEMENT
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
                let nouvelle = [info.pos.x, info.pos.y];
                let ecart = (nouvelle[0] - g.position[0]).abs().max((nouvelle[1] - g.position[1]).abs());
                (ecart > SEUIL_DEPLACEMENT && nouvelle.iter().all(|c| c.is_finite())).then_some((*n, nouvelle))
            })
            .collect()
    }
}

pub fn index_sortie(g: &Graph, n: NodeId, port: &str) -> Option<usize> {
    let kind = &g.node(n)?.kind;
    registry().get(kind)?.sorties.iter().position(|p| p.nom == port)
}

pub fn index_entree(g: &Graph, n: NodeId, port: &str) -> Option<usize> {
    let kind = &g.node(n)?.kind;
    registry().get(kind)?.entrees.iter().position(|p| p.nom == port)
}

pub fn nom_sortie(g: &Graph, n: NodeId, index: usize) -> Option<String> {
    registry().get(&g.node(n)?.kind)?.sorties.get(index).map(|p| p.nom.clone())
}

pub fn nom_entree(g: &Graph, n: NodeId, index: usize) -> Option<String> {
    registry().get(&g.node(n)?.kind)?.entrees.get(index).map(|p| p.nom.clone())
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

/// Liens (de, vers) d'un nœud, pour l'affichage.
pub fn liens_de<'a>(g: &'a Graph, n: NodeId) -> impl Iterator<Item = &'a Link> {
    g.links().filter(move |l| l.from.node == n || l.to.node == n)
}

pub fn port_ref(n: NodeId, port: &str) -> PortRef {
    PortRef { node: n, port: port.into() }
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

/// Reporte dans le graphe les déplacements faits dans l'éditeur.
pub fn appliquer_deplacements(h: &mut History, miroir: &Miroir, geste: u64) -> Result<(), String> {
    for (n, pos) in miroir.deplacements(h.graph()) {
        let cle = format!("move:{}:{geste}", n.0);
        appliquer(h, Command::MoveNode { node: n, position: pos }, Some(&cle))?;
    }
    Ok(())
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
            mi.snarl.get_node_info_mut(s).unwrap().pos = pos2(x, 7.0);
            appliquer_deplacements(&mut h, &mi, 1).unwrap();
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
}
