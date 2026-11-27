//! Copier, couper, coller, dupliquer : la logique, sans fenêtre.
//!
//! Le contenu du presse-papiers système est un JSON ([`Presse`]) : les nœuds copiés avec leurs
//! paramètres et leurs liaisons, et les liens qui les relient entre eux. Coller construit UN
//! lot de commandes (`RestoreNode` avec de nouveaux identifiants, `Connect`, `BindParam`) :
//! une seule entrée d'historique, annulable d'un coup. Le graphe n'est jamais modifié ici.

use std::collections::BTreeMap;

use projekt_graph::{Command, Graph, Link, Node, NodeId, ParamValue, PortRef};
use serde::{Deserialize, Serialize};

/// Marqueur du format, pour reconnaître notre JSON parmi n'importe quel texte copié.
const MARQUEUR: &str = "projekt.noeuds";

/// Nœuds copiés et liens internes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Presse {
    format: String,
    pub noeuds: Vec<Node>,
    pub liens: Vec<Link>,
}

impl Presse {
    pub fn vers_json(&self) -> String {
        serde_json::to_string(self).expect("presse-papiers sérialisable")
    }

    /// Lit un texte du presse-papiers ; `None` si ce n'est pas du contenu Projekt.
    pub fn depuis_json(texte: &str) -> Option<Presse> {
        let t = texte.trim_start();
        if !t.starts_with('{') {
            return None;
        }
        let p: Presse = serde_json::from_str(t).ok()?;
        (p.format == MARQUEUR && !p.noeuds.is_empty()).then_some(p)
    }

    /// Coin haut gauche de l'ensemble des nœuds copiés.
    pub fn coin(&self) -> [f32; 2] {
        let mut m = [f32::MAX, f32::MAX];
        for n in &self.noeuds {
            m[0] = m[0].min(n.position[0]);
            m[1] = m[1].min(n.position[1]);
        }
        m
    }
}

/// Copie les nœuds donnés (ceux qui n'existent pas sont ignorés) et les liens entre eux.
pub fn copier(g: &Graph, ids: &[NodeId]) -> Option<Presse> {
    let noeuds: Vec<Node> = g.nodes().filter(|n| ids.contains(&n.id)).cloned().collect();
    if noeuds.is_empty() {
        return None;
    }
    let liens = g
        .links()
        .filter(|l| noeuds.iter().any(|n| n.id == l.from.node) && noeuds.iter().any(|n| n.id == l.to.node))
        .cloned()
        .collect();
    Some(Presse { format: MARQUEUR.into(), noeuds, liens })
}

/// Lot qui colle la copie avec de nouveaux identifiants, son coin haut gauche en `ancre`.
/// Renvoie aussi les identifiants créés (dans l'ordre des nœuds copiés).
///
/// Les liaisons de paramètres vers un nœud copié sont reprises vers sa copie ; celles vers un
/// nœud resté en dehors le sont si ce nœud existe encore dans `g`, et abandonnées sinon.
pub fn commande_coller(g: &Graph, presse: &Presse, ancre: [f32; 2]) -> Option<(Command, Vec<NodeId>)> {
    if presse.noeuds.is_empty() || !ancre.iter().all(|c| c.is_finite()) {
        return None;
    }
    let depart = g.next_node_id().0;
    let nouveaux: BTreeMap<NodeId, NodeId> =
        presse.noeuds.iter().enumerate().map(|(i, n)| (n.id, NodeId(depart + i as u64))).collect();
    let coin = presse.coin();
    let mut cmds = vec![];
    let mut liaisons = vec![];
    for n in &presse.noeuds {
        let id = nouveaux[&n.id];
        let mut copie = n.clone();
        copie.id = id;
        copie.position = [n.position[0] - coin[0] + ancre[0], n.position[1] - coin[1] + ancre[1]];
        // Un paramètre qui désigne un nœud (rétroaction) suit la copie quand sa cible est copiée.
        if n.kind == "texture.retroaction"
            && let Some(ParamValue::Int(v)) = copie.params.get_mut("cible")
            && let Some(nv) = nouveaux.get(&NodeId(*v as u64)).filter(|_| *v > 0)
        {
            *v = nv.0 as i32;
        }
        for (param, mut l) in std::mem::take(&mut copie.liaisons) {
            if let Some(nv) = nouveaux.get(&l.source) {
                l.source = *nv;
            } else if g.node(l.source).is_none() {
                continue;
            }
            liaisons.push(Command::BindParam { node: id, param, liaison: l });
        }
        cmds.push(Command::RestoreNode { node: copie, links: vec![] });
    }
    for l in &presse.liens {
        let (Some(de), Some(vers)) = (nouveaux.get(&l.from.node), nouveaux.get(&l.to.node)) else { continue };
        cmds.push(Command::Connect { from: (*de, l.from.port.clone()), to: (*vers, l.to.port.clone()) });
    }
    cmds.extend(liaisons);
    Some((Command::Batch(cmds), nouveaux.into_values().collect()))
}

/// Duplique des nœuds sur place, décalés de `decalage` (copie + collage sans presse-papiers).
pub fn commande_dupliquer(g: &Graph, ids: &[NodeId], decalage: [f32; 2]) -> Option<(Command, Vec<NodeId>)> {
    let presse = copier(g, ids)?;
    let coin = presse.coin();
    commande_coller(g, &presse, [coin[0] + decalage[0], coin[1] + decalage[1]])
}

/// Fait un `Link` à partir de deux extrémités (aide pour les tests et l'insertion).
pub fn lien(de: (NodeId, &str), vers: (NodeId, &str)) -> Link {
    Link {
        from: PortRef { node: de.0, port: de.1.into() },
        to: PortRef { node: vers.0, port: vers.1.into() },
    }
}

#[cfg(test)]
mod tests {
    use projekt_graph::{History, Liaison};

    use super::*;
    use crate::sync::{appliquer, commande_relier};

    fn ajout(h: &mut History, kind: &str, x: f32) -> NodeId {
        appliquer(h, Command::AddNode { kind: kind.into(), position: [x, 5.0], nom: None }, None).unwrap().unwrap()
    }
    fn relier(h: &mut History, de: (NodeId, &str), vers: (NodeId, &str)) {
        let c = commande_relier(h.graph(), de, vers);
        appliquer(h, c, None).unwrap();
    }

    /// bruit -> mix.a, bruit2 -> mix.b ; mix -> sortie.
    fn exemple() -> (History, [NodeId; 4]) {
        let mut h = History::new(Graph::new());
        let b1 = ajout(&mut h, "texture.bruit", 0.0);
        let b2 = ajout(&mut h, "texture.bruit", 100.0);
        let m = ajout(&mut h, "texture.mix", 300.0);
        let s = ajout(&mut h, "sortie.ecran", 500.0);
        relier(&mut h, (b1, "sortie"), (m, "a"));
        relier(&mut h, (b2, "sortie"), (m, "b"));
        relier(&mut h, (m, "sortie"), (s, "entree"));
        (h, [b1, b2, m, s])
    }

    #[test]
    fn coller_est_un_seul_pas_d_annulation_avec_de_nouveaux_identifiants() {
        let (mut h, [b1, b2, m, _s]) = exemple();
        let presse = copier(h.graph(), &[b1, b2, m]).unwrap();
        assert_eq!(presse.noeuds.len(), 3);
        // Seuls les deux liens internes sont gardés (pas mix -> sortie).
        assert_eq!(presse.liens.len(), 2);
        let (cmd, crees) = commande_coller(h.graph(), &presse, [1000.0, 200.0]).unwrap();
        let revision = h.graph().revision();
        appliquer(&mut h, cmd, None).unwrap();
        assert_eq!(h.graph().revision(), revision + 1);
        assert_eq!(crees.len(), 3);
        assert!(crees.iter().all(|c| ![b1, b2, m].contains(c)));
        assert_eq!(h.graph().nodes().count(), 7);
        assert_eq!(h.graph().links().count(), 5);
        // Les liens internes relient bien les copies entre elles.
        let (c1, c2, cm) = (crees[0], crees[1], crees[2]);
        assert!(h.graph().links().any(|l| l.from.node == c1 && l.to.node == cm && l.to.port == "a"));
        assert!(h.graph().links().any(|l| l.from.node == c2 && l.to.node == cm && l.to.port == "b"));
        // Le coin haut gauche des copies est à l'ancre, la disposition relative est conservée.
        assert_eq!(h.graph().node(c1).unwrap().position, [1000.0, 200.0]);
        assert_eq!(h.graph().node(cm).unwrap().position, [1300.0, 200.0]);
        // Un seul undo retire tout ; un redo remet les mêmes identifiants.
        h.undo().unwrap();
        assert_eq!(h.graph().nodes().count(), 4);
        assert_eq!(h.graph().links().count(), 3);
        h.redo().unwrap();
        assert!(h.graph().node(cm).is_some());
        assert_eq!(h.graph().links().count(), 5);
    }

    #[test]
    fn le_json_fait_l_aller_retour_et_refuse_le_reste() {
        let (h, [b1, _, m, _]) = exemple();
        let presse = copier(h.graph(), &[b1, m]).unwrap();
        let json = presse.vers_json();
        assert_eq!(Presse::depuis_json(&json).unwrap(), presse);
        assert!(Presse::depuis_json("bonjour").is_none());
        assert!(Presse::depuis_json("{\"a\": 1}").is_none());
        assert!(Presse::depuis_json("").is_none());
    }

    #[test]
    fn coller_dans_un_autre_graphe_conserve_les_parametres() {
        let (mut h, [b1, ..]) = exemple();
        appliquer(&mut h, Command::SetParam { node: b1, param: "echelle".into(), value: ParamValue::Float(9.0) }, None).unwrap();
        let json = copier(h.graph(), &[b1]).unwrap().vers_json();
        let mut autre = History::new(Graph::new());
        let presse = Presse::depuis_json(&json).unwrap();
        let (cmd, crees) = commande_coller(autre.graph(), &presse, [0.0, 0.0]).unwrap();
        appliquer(&mut autre, cmd, None).unwrap();
        assert_eq!(crees, vec![NodeId(1)]);
        assert_eq!(autre.graph().node(NodeId(1)).unwrap().params["echelle"], ParamValue::Float(9.0));
    }

    #[test]
    fn dupliquer_decale_et_garde_les_liaisons() {
        let mut h = History::new(Graph::new());
        let c = ajout(&mut h, "canaux.constante", 0.0);
        let b = ajout(&mut h, "texture.bruit", 200.0);
        let liaison = Liaison::new(c, "a");
        // Le nom du canal n'est vérifié qu'à l'évaluation.
        appliquer(&mut h, Command::BindParam { node: b, param: "echelle".into(), liaison }, None).unwrap();

        // Les deux copiés : la copie du bruit lit la copie de la constante.
        let (cmd, crees) = commande_dupliquer(h.graph(), &[c, b], [40.0, 40.0]).unwrap();
        appliquer(&mut h, cmd, None).unwrap();
        let (c2, b2) = (crees[0], crees[1]);
        assert_eq!(h.graph().node(b2).unwrap().liaisons["echelle"].source, c2);
        assert_eq!(h.graph().node(c2).unwrap().position, [40.0, 45.0]);

        // Le bruit seul : sa copie reste liée à la constante d'origine, qui existe encore.
        let (cmd, crees) = commande_dupliquer(h.graph(), &[b], [0.0, 60.0]).unwrap();
        appliquer(&mut h, cmd, None).unwrap();
        assert_eq!(h.graph().node(crees[0]).unwrap().liaisons["echelle"].source, c);
        h.undo().unwrap();
        assert_eq!(h.graph().nodes().count(), 4);
    }

    #[test]
    fn rien_a_copier_ou_a_coller() {
        let (h, _) = exemple();
        assert!(copier(h.graph(), &[]).is_none());
        assert!(copier(h.graph(), &[NodeId(999)]).is_none());
        let presse = copier(h.graph(), &[NodeId(1)]).unwrap();
        assert!(commande_coller(h.graph(), &presse, [f32::NAN, 0.0]).is_none());
    }
}
