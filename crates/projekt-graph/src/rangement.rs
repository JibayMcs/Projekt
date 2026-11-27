//! Rangement automatique : dispose les nœuds d'un niveau (racine ou composant) de gauche à
//! droite selon le flux. Chaque nœud va dans une colonne égale à sa profondeur depuis les
//! sources ; l'ordre dans une colonne réduit les croisements de fils (balayages par
//! barycentre) ; l'espacement suit la taille estimée de chaque nœud.
//!
//! Le résultat est une [`Command::Batch`] de [`Command::MoveNode`] : un seul pas d'annulation.

use std::collections::{BTreeMap, BTreeSet};

use crate::{Command, Graph, NodeId, PortType};

/// Écart horizontal entre deux colonnes (unités du graphe).
pub const ECART_COLONNES: f32 = 96.0;
/// Écart vertical entre deux nœuds d'une même colonne (unités du graphe).
pub const ECART_LIGNES: f32 = 48.0;
/// Largeur d'un nœud à l'écran, en unités du graphe (aperçu de 168 et marges).
pub const LARGEUR_NOEUD: f32 = 200.0;
/// Nombre de balayages par barycentre (aller et retour alternés).
const BALAYAGES: usize = 8;

/// Taille estimée d'un nœud, en unités du graphe : entête, lignes de ports (empilées), corps
/// (aperçu d'image, courbe, valeur), pastilles de modulation. Estimation volontairement large :
/// elle sert à espacer les nœuds, pas à les dessiner.
pub fn taille_estimee(g: &Graph, id: NodeId) -> [f32; 2] {
    let Some(n) = g.node(id) else { return [LARGEUR_NOEUD, 80.0] };
    let entrees = g.entrees_de(id).len() as f32;
    let sorties = g.sorties_de(id);
    let corps = if g.est_composant(id) {
        APERCU + 24.0
    } else if sorties.iter().any(|p| p.type_ == PortType::Texture) || n.kind == "sortie.ecran" {
        APERCU + 8.0
    } else if sorties.iter().any(|p| p.type_ == PortType::Canaux) {
        62.0
    } else {
        24.0
    };
    let hauteur = 40.0 + entrees * 24.0 + corps + sorties.len() as f32 * 24.0 + n.liaisons.len() as f32 * 30.0;
    [LARGEUR_NOEUD, hauteur]
}

/// Hauteur d'un aperçu d'image (à l'écran : 94.5).
const APERCU: f32 = 96.0;

/// Commande qui range les nœuds `noeuds` (la sélection), ou tous les nœuds du niveau `niveau`
/// si `noeuds` est `None`. Les nœuds qui ne sont pas dans `niveau` sont ignorés.
pub fn ranger(g: &Graph, niveau: Option<NodeId>, noeuds: Option<&[NodeId]>) -> Command {
    let choisis: Vec<NodeId> = match noeuds {
        Some(s) => s.iter().copied().filter(|id| g.node(*id).is_some_and(|n| n.parent == niveau)).collect(),
        None => g.enfants(niveau).map(|n| n.id).collect(),
    };
    commande_positions(g, &choisis)
}

/// Commande qui range tous les niveaux du graphe (racine et chaque composant) en une fois.
pub fn ranger_tous_niveaux(g: &Graph) -> Command {
    let mut niveaux: Vec<Option<NodeId>> = vec![None];
    niveaux.extend(g.nodes().filter(|n| g.est_composant(n.id)).map(|n| Some(n.id)));
    let mut tous = Vec::new();
    for niveau in niveaux {
        let ids: Vec<NodeId> = g.enfants(niveau).map(|n| n.id).collect();
        if let Command::Batch(v) = commande_positions(g, &ids) {
            tous.extend(v);
        }
    }
    Command::Batch(tous)
}

/// Lot de déplacements pour les nœuds `ids` (seuls ceux qui bougent sont retenus).
fn commande_positions(g: &Graph, ids: &[NodeId]) -> Command {
    let deplacements = disposition(g, ids)
        .into_iter()
        .filter(|(id, p)| g.node(*id).is_some_and(|n| n.position != *p))
        .map(|(node, position)| Command::MoveNode { node, position })
        .collect();
    Command::Batch(deplacements)
}

/// Nouvelles positions (coin haut-gauche) des nœuds `noeuds`, rangés de gauche à droite. Seuls
/// les liens et liaisons entre nœuds de `noeuds` comptent. L'origine est le coin haut-gauche
/// de l'ancienne boîte englobante.
pub fn disposition(g: &Graph, noeuds: &[NodeId]) -> Vec<(NodeId, [f32; 2])> {
    let mut ids: Vec<NodeId> = noeuds.to_vec();
    ids.sort_by(|a, b| {
        let pa = g.node(*a).map_or([0.0; 2], |n| n.position);
        let pb = g.node(*b).map_or([0.0; 2], |n| n.position);
        pa[1].total_cmp(&pb[1]).then(pa[0].total_cmp(&pb[0])).then(a.cmp(b))
    });
    ids.dedup();
    let n = ids.len();
    if n == 0 {
        return vec![];
    }
    let indice: BTreeMap<NodeId, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();

    // Arcs du flux : liens, et dépendances de liaison (le canal source est lu avant).
    let mut arcs: BTreeSet<(usize, usize)> = BTreeSet::new();
    for l in g.links() {
        if let (Some(&a), Some(&b)) = (indice.get(&l.from.node), indice.get(&l.to.node))
            && a != b
        {
            arcs.insert((a, b));
        }
    }
    for (i, id) in ids.iter().enumerate() {
        let Some(node) = g.node(*id) else { continue };
        for liaison in node.liaisons.values() {
            if let Some(&a) = indice.get(&liaison.source)
                && a != i
            {
                arcs.insert((a, i));
            }
        }
    }
    let mut sortants: Vec<Vec<usize>> = vec![vec![]; n];
    for &(a, b) in &arcs {
        sortants[a].push(b);
    }

    // Parcours en profondeur : un arc vers un nœud encore ouvert est un cycle, il est ignoré.
    let mut etat = vec![0u8; n];
    let mut fin = Vec::with_capacity(n);
    for depart in 0..n {
        if etat[depart] != 0 {
            continue;
        }
        etat[depart] = 1;
        let mut pile = vec![(depart, 0usize)];
        while let Some(&(v, k)) = pile.last() {
            if k < sortants[v].len() {
                pile.last_mut().expect("pile non vide").1 += 1;
                let w = sortants[v][k];
                if etat[w] == 0 {
                    etat[w] = 1;
                    pile.push((w, 0));
                }
            } else {
                etat[v] = 2;
                fin.push(v);
                pile.pop();
            }
        }
    }
    let mut rang_fin = vec![0usize; n];
    for (r, &v) in fin.iter().enumerate() {
        rang_fin[v] = r;
    }
    // Arcs sans cycle : le nœud d'arrivée finit avant celui de départ.
    let dag: Vec<(usize, usize)> = arcs.iter().copied().filter(|&(a, b)| rang_fin[b] < rang_fin[a]).collect();
    let mut entrants: Vec<Vec<usize>> = vec![vec![]; n];
    let mut sortants_dag: Vec<Vec<usize>> = vec![vec![]; n];
    for &(a, b) in &dag {
        sortants_dag[a].push(b);
        entrants[b].push(a);
    }

    // Colonne = profondeur (plus long chemin depuis une source), dans l'ordre topologique.
    let mut couche = vec![0usize; n];
    for &v in fin.iter().rev() {
        for &w in &sortants_dag[v] {
            couche[w] = couche[w].max(couche[v] + 1);
        }
    }
    let nb = couche.iter().copied().max().unwrap_or(0) + 1;
    let mut couches: Vec<Vec<usize>> = vec![vec![]; nb];
    for v in 0..n {
        couches[couche[v]].push(v);
    }
    let mut rang = vec![0usize; n];
    remettre_rangs(&couches, &mut rang);

    // Ordre dans chaque colonne : barycentres des voisins de la colonne adjacente, aller-retour.
    let mut meilleur = couches.clone();
    let mut meilleur_croisements = croisements(&rang, &couche, &dag);
    for balayage in 0..BALAYAGES {
        let avant = balayage % 2 == 0;
        let colonnes: Vec<usize> = if avant { (1..nb).collect() } else { (0..nb - 1).rev().collect() };
        for l in colonnes {
            let (voisins, cible) = if avant { (&entrants, l - 1) } else { (&sortants_dag, l + 1) };
            let mut cles: Vec<(f32, usize)> = couches[l]
                .iter()
                .map(|&v| {
                    let proches: Vec<usize> = voisins[v].iter().filter(|&&u| couche[u] == cible).map(|&u| rang[u]).collect();
                    let cle = if proches.is_empty() { rang[v] as f32 } else { proches.iter().sum::<usize>() as f32 / proches.len() as f32 };
                    (cle, v)
                })
                .collect();
            cles.sort_by(|a, b| a.0.total_cmp(&b.0));
            couches[l] = cles.into_iter().map(|(_, v)| v).collect();
            remettre_rangs(&couches, &mut rang);
        }
        let c = croisements(&rang, &couche, &dag);
        if c < meilleur_croisements {
            meilleur_croisements = c;
            meilleur = couches.clone();
        }
    }
    let couches = meilleur;

    // Coordonnées : colonnes côte à côte (largeur de la plus large), nœuds empilés et centrés.
    let minx = ids.iter().filter_map(|id| g.node(*id)).map(|n| n.position[0]).fold(f32::INFINITY, f32::min);
    let miny = ids.iter().filter_map(|id| g.node(*id)).map(|n| n.position[1]).fold(f32::INFINITY, f32::min);
    let tailles: Vec<[f32; 2]> = ids.iter().map(|id| taille_estimee(g, *id)).collect();
    let hauteurs: Vec<f32> = couches
        .iter()
        .map(|col| col.iter().map(|&v| tailles[v][1]).sum::<f32>() + ECART_LIGNES * col.len().saturating_sub(1) as f32)
        .collect();
    let haut = hauteurs.iter().copied().fold(0.0, f32::max);
    let mut pos = vec![[0.0f32; 2]; n];
    let mut x = minx;
    for (l, col) in couches.iter().enumerate() {
        let mut y = miny + (haut - hauteurs[l]) / 2.0;
        let mut largeur = 0.0f32;
        for &v in col {
            pos[v] = [x, y];
            y += tailles[v][1] + ECART_LIGNES;
            largeur = largeur.max(tailles[v][0]);
        }
        x += largeur + ECART_COLONNES;
    }
    ids.iter().enumerate().map(|(i, id)| (*id, pos[i])).collect()
}

/// Recopie le rang (position dans la colonne) de chaque nœud.
fn remettre_rangs(couches: &[Vec<usize>], rang: &mut [usize]) {
    for col in couches {
        for (r, &v) in col.iter().enumerate() {
            rang[v] = r;
        }
    }
}

/// Nombre de croisements entre fils de colonnes adjacentes (arcs de l'acyclique seulement).
fn croisements(rang: &[usize], couche: &[usize], dag: &[(usize, usize)]) -> usize {
    let arcs: Vec<(usize, usize)> = dag.iter().copied().filter(|&(a, b)| couche[b] == couche[a] + 1).collect();
    let mut total = 0;
    for (i, &(a1, b1)) in arcs.iter().enumerate() {
        for &(a2, b2) in &arcs[i + 1..] {
            if couche[a1] != couche[a2] {
                continue;
            }
            let (da, db) = (rang[a1].cmp(&rang[a2]), rang[b1].cmp(&rang[b2]));
            if da != db && da != std::cmp::Ordering::Equal && db != std::cmp::Ordering::Equal {
                total += 1;
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ajoute(g: &mut Graph, kind: &str, position: [f32; 2]) -> NodeId {
        g.apply(Command::AddNode { kind: kind.into(), position, nom: None }).unwrap().created.unwrap()
    }

    /// Rectangles (coin, taille) de tous les nœuds du niveau racine, après application du rangement.
    fn rectangles_apres(g: &mut Graph, cmd: Command) -> Vec<(NodeId, [f32; 2], [f32; 2])> {
        g.apply(cmd).unwrap();
        g.nodes()
            .filter(|n| n.parent.is_none())
            .map(|n| (n.id, n.position, taille_estimee(g, n.id)))
            .collect()
    }

    /// Vrai si deux rectangles se recouvrent (un contact de bord ne compte pas).
    fn se_recouvrent(a: ([f32; 2], [f32; 2]), b: ([f32; 2], [f32; 2])) -> bool {
        let (pa, ta) = a;
        let (pb, tb) = b;
        pa[0] < pb[0] + tb[0] && pb[0] < pa[0] + ta[0] && pa[1] < pb[1] + tb[1] && pb[1] < pa[1] + ta[1]
    }

    fn sans_recouvrement(rects: &[(NodeId, [f32; 2], [f32; 2])]) {
        for (i, a) in rects.iter().enumerate() {
            for b in &rects[i + 1..] {
                assert!(!se_recouvrent((a.1, a.2), (b.1, b.2)), "{:?} et {:?} se recouvrent", a.0, b.0);
            }
        }
    }

    #[test]
    fn chaine_rangee_de_gauche_a_droite_sans_recouvrement() {
        let mut g = Graph::default();
        // Trois nœuds empilés au même endroit : le rangement doit les étaler par colonnes.
        let a = ajoute(&mut g, "texture.couleur", [0.0, 0.0]);
        let b = ajoute(&mut g, "texture.mix", [0.0, 0.0]);
        let c = ajoute(&mut g, "sortie.ecran", [0.0, 0.0]);
        g.apply(Command::Connect { from: (a, "sortie".into()), to: (b, "a".into()) }).unwrap();
        g.apply(Command::Connect { from: (b, "sortie".into()), to: (c, "entree".into()) }).unwrap();
        let cmd = ranger(&g, None, None);
        let rects = rectangles_apres(&mut g, cmd);
        sans_recouvrement(&rects);
        let x = |id: NodeId| rects.iter().find(|r| r.0 == id).unwrap().1[0];
        assert!(x(a) < x(b) && x(b) < x(c), "le flux doit aller de gauche à droite");
    }

    #[test]
    fn un_embranchement_est_range_sans_recouvrement() {
        // Une source alimente deux mélanges, eux-mêmes reliés à la sortie : même colonne pour
        // les deux branches, la sortie à droite de toutes.
        let mut g = Graph::default();
        let a = ajoute(&mut g, "texture.couleur", [0.0, 0.0]);
        let b = ajoute(&mut g, "texture.mix", [0.0, 0.0]);
        let c = ajoute(&mut g, "texture.mix", [0.0, 0.0]);
        let s = ajoute(&mut g, "sortie.ecran", [0.0, 0.0]);
        g.apply(Command::Connect { from: (a, "sortie".into()), to: (b, "a".into()) }).unwrap();
        g.apply(Command::Connect { from: (a, "sortie".into()), to: (c, "a".into()) }).unwrap();
        g.apply(Command::Connect { from: (b, "sortie".into()), to: (s, "entree".into()) }).unwrap();
        let cmd = ranger(&g, None, None);
        let rects = rectangles_apres(&mut g, cmd);
        sans_recouvrement(&rects);
        let x = |id: NodeId| rects.iter().find(|r| r.0 == id).unwrap().1[0];
        assert!(x(a) < x(b) && x(b) < x(s) && x(c) < x(s));
        assert_eq!(x(b), x(c), "les deux branches sont dans la même colonne");
    }

    #[test]
    fn ranger_sans_noeud_ne_cree_aucune_annulation() {
        // Ctrl+R avec une sélection hors du niveau courant : le lot de déplacements est vide.
        let mut g = Graph::default();
        let a = ajoute(&mut g, "texture.couleur", [0.0, 0.0]);
        let mut h = crate::History::new(g);
        let cmd = ranger(h.graph(), None, Some(&[]));
        h.apply(cmd).unwrap();
        assert!(!h.can_undo(), "un rangement vide n'a rien à annuler");
        assert!(h.graph().node(a).is_some());
    }

    #[test]
    fn un_rangement_s_annule_en_un_seul_pas() {
        let mut g = Graph::default();
        let a = ajoute(&mut g, "texture.couleur", [0.0, 0.0]);
        let b = ajoute(&mut g, "sortie.ecran", [0.0, 0.0]);
        g.apply(Command::Connect { from: (a, "sortie".into()), to: (b, "entree".into()) }).unwrap();
        let avant = g.clone();
        let cmd = ranger(&g, None, None);
        let applique = g.apply(cmd).unwrap();
        g.apply(applique.inverse).unwrap();
        assert_eq!(g, avant);
    }

    /// Les exemples v3 : après rangement de tous les niveaux, aucun nœud ne se recouvre.
    #[test]
    fn exemples_v3_sans_recouvrement_apres_ranger() {
        let dossier = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/v3");
        let mut trouves = 0;
        for entree in std::fs::read_dir(dossier).unwrap() {
            let chemin = entree.unwrap().path();
            if chemin.extension().is_none_or(|e| e != "projekt") {
                continue;
            }
            trouves += 1;
            let mut g = Graph::from_json(&std::fs::read_to_string(&chemin).unwrap()).unwrap();
            let cmd = ranger_tous_niveaux(&g);
            g.apply(cmd).unwrap();
            let niveaux: Vec<Option<NodeId>> = std::iter::once(None).chain(g.nodes().filter(|n| g.est_composant(n.id)).map(|n| Some(n.id))).collect();
            for niveau in niveaux {
                let rects: Vec<(NodeId, [f32; 2], [f32; 2])> =
                    g.enfants(niveau).map(|n| (n.id, n.position, taille_estimee(&g, n.id))).collect();
                sans_recouvrement(&rects);
            }
        }
        assert!(trouves >= 5, "exemples v3 introuvables dans {dossier}");
    }
}
