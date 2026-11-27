//! Recherche de type de nœud à l'ajout (Tab, clic droit) et insertion sur un lien.
//! Logique pure, sans fenêtre.

use projekt_graph::{Command, Graph, Link, Node, NodeId, NodeKindDef, registry};

/// Minuscules sans accents : « Dégradé » et « degrade » se rejoignent.
fn plier(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' | 'ä' => 'a',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Note de `texte` pour `requete` (déjà pliée) : `None` si aucune correspondance.
/// Une sous-chaîne vaut mieux qu'une suite de lettres dispersées ; le début du texte ou d'un
/// mot est favorisé ; une suite dispersée est pénalisée par ses trous.
fn note(requete: &str, texte: &str) -> Option<i32> {
    let t = plier(texte);
    if let Some(i) = t.find(requete) {
        let debut_de_mot = i == 0 || !t[..i].chars().next_back().is_some_and(char::is_alphanumeric);
        let exact = t == requete;
        return Some(1000 + if exact { 500 } else { 0 } + if debut_de_mot { 200 } else { 0 } - i as i32);
    }
    let lettres: Vec<char> = t.chars().collect();
    let mut pos = 0;
    let (mut trous, mut dernier) = (0i32, None::<usize>);
    for q in requete.chars() {
        let i = lettres[pos..].iter().position(|c| *c == q)? + pos;
        if let Some(d) = dernier {
            trous += (i - d - 1) as i32;
        }
        dernier = Some(i);
        pos = i + 1;
    }
    Some((500 - trous * 10 - dernier.unwrap_or(0) as i32).max(1))
}

/// Types de nœuds correspondant à `requete`, du plus pertinent au moins pertinent (libellé,
/// puis identifiant, puis catégorie). Requête vide : tous, dans l'ordre du registre.
pub fn rechercher<'a>(requete: &str, defs: impl Iterator<Item = &'a NodeKindDef>) -> Vec<&'a NodeKindDef> {
    let q = plier(requete.trim());
    if q.is_empty() {
        return defs.collect();
    }
    let mut v: Vec<(i32, &NodeKindDef)> = defs
        .filter_map(|d| {
            let n = [note(&q, &d.libelle).map(|n| n * 3), note(&q, &d.id).map(|n| n * 2), note(&q, &d.categorie)];
            n.into_iter().flatten().max().map(|n| (n, d))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|(_, d)| d).collect()
}

/// Largeur estimée d'un nœud et hauteur estimée de la ligne de ses ports, dans le repère
/// du graphe : l'éditeur ne donne pas la position réelle des ports au graphe.
const LARGEUR_NOEUD: f32 = 190.0;
const HAUTEUR_PORT: f32 = 40.0;

fn distance_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (abx, aby) = (b[0] - a[0], b[1] - a[1]);
    let longueur2 = abx * abx + aby * aby;
    let t = if longueur2 <= f32::EPSILON { 0.0 } else { (((p[0] - a[0]) * abx + (p[1] - a[1]) * aby) / longueur2).clamp(0.0, 1.0) };
    ((p[0] - (a[0] + t * abx)).powi(2) + (p[1] - (a[1] + t * aby)).powi(2)).sqrt()
}

/// Lien le plus proche du point `p` (repère du graphe) à moins de `tolerance`, d'après la
/// position estimée de ses extrémités. Seuls les liens de la racine sont considérés.
pub fn lien_sous_point(g: &Graph, p: [f32; 2], tolerance: f32) -> Option<Link> {
    lien_sous_point_dans(g, p, tolerance, None)
}

/// Comme [`lien_sous_point`], parmi les liens du composant `niveau` (racine si `None`).
pub fn lien_sous_point_dans(g: &Graph, p: [f32; 2], tolerance: f32, niveau: Option<projekt_graph::NodeId>) -> Option<Link> {
    g.links()
        .filter(|l| g.parent_de(l.from.node) == niveau)
        .filter_map(|l| {
            let a = g.node(l.from.node)?.position;
            let b = g.node(l.to.node)?.position;
            let d = distance_segment(p, [a[0] + LARGEUR_NOEUD, a[1] + HAUTEUR_PORT], [b[0], b[1] + HAUTEUR_PORT]);
            (d <= tolerance).then_some((d, l))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, l)| l.clone())
}

/// Lot qui insère un nœud de type `kind` au milieu du lien `l` : le lien est remplacé par
/// source -> nouveau -> cible (premier port de même type de chaque côté). `None` si le type
/// n'a pas de port compatible ; le graphe refuse le lot s'il crée un cycle.
pub fn commande_inserer_sur_lien(g: &Graph, kind: &str, position: [f32; 2], l: &Link) -> Option<(Command, NodeId)> {
    let def = registry().get(kind)?;
    let type_ = g.sorties_de(l.from.node).into_iter().find(|p| p.nom == l.from.port)?.type_;
    let entree = def.entrees.iter().find(|p| p.type_ == type_)?;
    let sortie = def.sorties.iter().find(|p| p.type_ == type_)?;
    let id = g.next_node_id();
    let noeud = Node {
        id,
        kind: kind.into(),
        nom: def.libelle.clone(),
        position,
        params: def.parametres.iter().map(|p| (p.id.clone(), p.defaut.clone())).collect(),
        liaisons: Default::default(),
        // Inséré au niveau du lien (dans le composant ouvert, le cas échéant).
        parent: g.parent_de(l.from.node),
        exposes: Default::default(),
    };
    let de = (l.from.node, l.from.port.clone());
    let vers = (l.to.node, l.to.port.clone());
    Some((
        Command::Batch(vec![
            Command::Disconnect { from: de.clone(), to: vers.clone() },
            Command::RestoreNode { node: noeud, links: vec![] },
            Command::Connect { from: de, to: (id, entree.nom.clone()) },
            Command::Connect { from: (id, sortie.nom.clone()), to: vers },
        ]),
        id,
    ))
}

#[cfg(test)]
mod tests {
    use projekt_graph::History;

    use super::*;
    use crate::sync::{appliquer, commande_relier};

    fn ids(requete: &str) -> Vec<String> {
        rechercher(requete, registry().list()).into_iter().map(|d| d.id.clone()).collect()
    }

    #[test]
    fn requete_vide_renvoie_tout_le_registre() {
        assert_eq!(ids("").len(), registry().list().count());
        assert_eq!(ids("   ").len(), registry().list().count());
    }

    #[test]
    fn le_filtre_est_approximatif_et_ignore_accents_et_casse() {
        assert!(ids("bruit")[0].ends_with(".bruit"));
        assert_eq!(ids("BRUIT")[0], ids("bruit")[0]);
        assert_eq!(ids("texture bruit").first(), None);
        assert_eq!(ids("texture.bruit")[0], "texture.bruit");
        // Lettres dispersées : « tbr » retrouve texture.bruit.
        assert!(ids("tbr").contains(&"texture.bruit".to_string()));
        // Accents : « degrade » trouve « Dégradé ».
        assert!(ids("degrade").contains(&"texture.degrade".to_string()));
        assert!(ids("zzzzqq").is_empty());
    }

    #[test]
    fn le_filtre_porte_sur_l_identifiant_et_la_categorie() {
        assert!(ids("texture.mix").contains(&"texture.mix".to_string()));
        let canaux = ids("canaux");
        assert!(!canaux.is_empty());
        assert!(canaux.iter().any(|i| i.starts_with("canaux.")));
    }

    #[test]
    fn un_libelle_exact_passe_avant_une_correspondance_dispersee() {
        let r = ids("mix");
        assert_eq!(r[0], "texture.mix");
    }

    fn ajout(h: &mut History, kind: &str, x: f32) -> NodeId {
        appliquer(h, Command::AddNode { kind: kind.into(), position: [x, 0.0], nom: None }, None).unwrap().unwrap()
    }

    #[test]
    fn inserer_sur_un_lien_est_un_seul_pas() {
        let mut h = History::new(Graph::new());
        let b = ajout(&mut h, "texture.bruit", 0.0);
        let s = ajout(&mut h, "sortie.ecran", 600.0);
        let c = commande_relier(h.graph(), (b, "sortie"), (s, "entree"));
        appliquer(&mut h, c, None).unwrap();

        // Un point sur le lien (entre les deux extrémités estimées) le trouve, un point loin non.
        let l = lien_sous_point(h.graph(), [400.0, 40.0], 12.0).unwrap();
        assert_eq!((l.from.node, l.to.node), (b, s));
        assert!(lien_sous_point(h.graph(), [400.0, 300.0], 12.0).is_none());

        let (cmd, nouveau) = commande_inserer_sur_lien(h.graph(), "texture.niveaux", [300.0, 0.0], &l).unwrap();
        appliquer(&mut h, cmd, None).unwrap();
        assert_eq!(h.graph().links().count(), 2);
        assert!(h.graph().links().any(|l| l.from.node == b && l.to.node == nouveau));
        assert!(h.graph().links().any(|l| l.from.node == nouveau && l.to.node == s));
        h.undo().unwrap();
        assert_eq!(h.graph().nodes().count(), 2);
        assert!(h.graph().links().any(|l| l.from.node == b && l.to.node == s));
    }

    #[test]
    fn un_type_sans_port_compatible_ne_s_insere_pas() {
        let mut h = History::new(Graph::new());
        let b = ajout(&mut h, "texture.bruit", 0.0);
        let s = ajout(&mut h, "sortie.ecran", 600.0);
        let c = commande_relier(h.graph(), (b, "sortie"), (s, "entree"));
        appliquer(&mut h, c, None).unwrap();
        let l = h.graph().links().next().unwrap().clone();
        assert!(commande_inserer_sur_lien(h.graph(), "valeur.lfo", [0.0, 0.0], &l).is_none());
    }
}
