//! Sous-graphes : composants, ports de composant, paramètres exposés, chemins, fichiers.
//!
//! Le graphe reste à plat : chaque nœud porte le composant qui le contient (`Node::parent`,
//! absent à la racine) et les identifiants sont uniques dans tout le projet. Un composant
//! (`composant`) est un nœud structurel ; ses ports sont les nœuds `composant.entree` et
//! `composant.sortie` qu'il contient (le nom du nœud est le nom du port, son paramètre
//! `type` le type). Un lien relie toujours deux nœuds du même niveau.
//!
//! L'évaluation aplatit sans rien copier : [`Graph::source_effective`] suit un lien à
//! travers les ports jusqu'au nœud calculé qui produit la donnée. Chaque instance d'un
//! composant a ses propres nœuds, donc ses propres caches et états (rétroaction, vidéo).
//!
//! Adressage (prévu pour le MCP) : [`Graph::chemin`] et [`Graph::resoudre_chemin`]
//! (`Composant/Sous-composant/Nœud`, un segment pouvant aussi s'écrire `#id` ou `nom#id`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{Command, Graph, GraphError, Link, Node, NodeId, ParamDef, ParamValue, PortDef, PortRef, PortType, registry};

/// Type d'un composant.
pub const KIND_COMPOSANT: &str = "composant";
/// Type d'une entrée de composant.
pub const KIND_ENTREE: &str = "composant.entree";
/// Type d'une sortie de composant.
pub const KIND_SORTIE: &str = "composant.sortie";
/// Paramètre de type d'un port de composant.
pub const PARAM_TYPE: &str = "type";
/// Port (unique) de la sortie d'un nœud `composant.entree`.
pub const PORT_ENTREE_INTERNE: &str = "sortie";
/// Port (unique) de l'entrée d'un nœud `composant.sortie`.
pub const PORT_SORTIE_INTERNE: &str = "entree";
/// Marqueur du format des fichiers `*.projekt-comp`.
pub const FORMAT_FICHIER: &str = "projekt.composant";
/// Extension des fichiers de composant.
pub const EXTENSION: &str = "projekt-comp";

const TYPES: [PortType; 4] = [PortType::Texture, PortType::Canaux, PortType::Geometrie, PortType::Valeur];

/// Paramètre `type` des ports de composant (liste déroulante).
pub fn parametre_type() -> ParamDef {
    ParamDef::new(PARAM_TYPE, "Type", ParamValue::Int(0)).choix(&["Texture", "Canaux", "Géométrie", "Valeur"])
}

/// Valeur du paramètre `type` pour un type de port.
pub fn entier_du_type(t: PortType) -> i32 {
    TYPES.iter().position(|x| *x == t).unwrap_or(0) as i32
}

fn type_depuis_entier(v: i32) -> PortType {
    TYPES.get(v.max(0) as usize).copied().unwrap_or(PortType::Texture)
}

/// Paramètre interne exposé sur un composant : le nœud (descendant du composant) et son
/// paramètre. La valeur reste dans le nœud ; le composant en est un raccourci.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParamExpose {
    pub node: NodeId,
    pub param: String,
}

/// Contenu d'un fichier `*.projekt-comp` : un composant (le premier nœud, sans parent),
/// tout son contenu et ses liens internes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FichierComposant {
    pub format: String,
    pub version: u32,
    pub noeuds: Vec<Node>,
    pub liens: Vec<Link>,
}

impl FichierComposant {
    pub fn vers_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("composant sérialisable")
    }

    pub fn depuis_json(texte: &str) -> Result<Self, GraphError> {
        let f: Self = serde_json::from_str(texte).map_err(|e| GraphError::Json(e.to_string()))?;
        if f.format != FORMAT_FICHIER {
            return Err(GraphError::Json(format!("format « {} » inattendu (attendu : {FORMAT_FICHIER})", f.format)));
        }
        if f.version == 0 || f.version > crate::MODEL_VERSION {
            return Err(GraphError::VersionNonSupportee(f.version));
        }
        match f.noeuds.first() {
            Some(n) if n.kind == KIND_COMPOSANT && n.parent.is_none() => Ok(f),
            _ => Err(GraphError::Json("le fichier ne commence pas par un composant".into())),
        }
    }

    /// Nom du composant contenu.
    pub fn nom(&self) -> &str {
        self.noeuds.first().map_or("", |n| n.nom.as_str())
    }

    /// Lot qui importe le composant dans `g` (nouveaux identifiants), en `position`, dans le
    /// composant `parent` (racine si `None`). Renvoie aussi l'identifiant du composant créé.
    pub fn commande_importer(&self, g: &Graph, position: [f32; 2], parent: Option<NodeId>) -> Result<(Command, NodeId), GraphError> {
        let racine = self.noeuds.first().ok_or(GraphError::Json("composant vide".into()))?;
        let depart = g.next_node_id().0;
        let nouveaux: BTreeMap<NodeId, NodeId> =
            self.noeuds.iter().enumerate().map(|(i, n)| (n.id, NodeId(depart + i as u64))).collect();
        let mut noeuds = self.noeuds.clone();
        // Parents d'abord : un nœud ne peut être restauré que dans un composant existant.
        let profondeur = |n: &Node| {
            let mut p = 0;
            let mut courant = n.parent;
            while let Some(c) = courant {
                p += 1;
                courant = self.noeuds.iter().find(|x| x.id == c).and_then(|x| x.parent);
                if p > self.noeuds.len() {
                    break;
                }
            }
            p
        };
        noeuds.sort_by_key(|n| profondeur(n));
        let mut cmds = vec![];
        let mut liaisons = vec![];
        for n in noeuds {
            let mut copie = n.clone();
            copie.id = nouveaux[&n.id];
            if n.id == racine.id {
                copie.parent = parent;
                copie.position = position;
            } else {
                copie.parent = Some(*n.parent.and_then(|p| nouveaux.get(&p)).ok_or(GraphError::NoeudInconnu(n.id))?);
            }
            remapper_references(&mut copie, &nouveaux);
            for (param, mut l) in std::mem::take(&mut copie.liaisons) {
                let Some(source) = nouveaux.get(&l.source) else { continue };
                l.source = *source;
                liaisons.push(Command::BindParam { node: copie.id, param, liaison: l });
            }
            for e in copie.exposes.values_mut() {
                if let Some(nv) = nouveaux.get(&e.node) {
                    e.node = *nv;
                }
            }
            cmds.push(Command::RestoreNode { node: copie, links: vec![] });
        }
        for l in &self.liens {
            let (Some(de), Some(vers)) = (nouveaux.get(&l.from.node), nouveaux.get(&l.to.node)) else { continue };
            cmds.push(Command::Connect { from: (*de, l.from.port.clone()), to: (*vers, l.to.port.clone()) });
        }
        cmds.extend(liaisons);
        Ok((Command::Batch(cmds), nouveaux[&racine.id]))
    }
}

/// Un paramètre qui désigne un nœud (la cible d'une rétroaction) suit la copie quand sa
/// cible est copiée avec lui.
pub fn remapper_references(n: &mut Node, nouveaux: &BTreeMap<NodeId, NodeId>) {
    if n.kind == "texture.retroaction"
        && let Some(ParamValue::Int(v)) = n.params.get_mut("cible")
        && *v > 0
        && let Some(nv) = nouveaux.get(&NodeId(*v as u64))
    {
        *v = nv.0 as i32;
    }
}

impl Graph {
    /// Vrai si `id` est un composant.
    pub fn est_composant(&self, id: NodeId) -> bool {
        self.node(id).is_some_and(|n| n.kind == KIND_COMPOSANT)
    }

    /// Vrai si `id` est une entrée ou une sortie de composant.
    pub fn est_port(&self, id: NodeId) -> bool {
        self.node(id).is_some_and(|n| est_kind_port(&n.kind))
    }

    /// Composant qui contient `id` (`None` à la racine ou si le nœud n'existe pas).
    pub fn parent_de(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).and_then(|n| n.parent)
    }

    /// Nœuds directement contenus dans `parent` (`None` : la racine).
    pub fn enfants(&self, parent: Option<NodeId>) -> impl Iterator<Item = &Node> {
        self.nodes().filter(move |n| n.parent == parent)
    }

    /// Vrai si `n` est contenu (directement ou non) dans `ancetre`.
    pub fn est_descendant(&self, n: NodeId, ancetre: NodeId) -> bool {
        let mut courant = self.parent_de(n);
        let mut garde = 0;
        while let Some(c) = courant {
            if c == ancetre {
                return true;
            }
            garde += 1;
            if garde > self.nodes.len() {
                return false;
            }
            courant = self.parent_de(c);
        }
        false
    }

    /// Composants du chemin de la racine jusqu'à `niveau` inclus (fil d'Ariane).
    pub fn ancetres(&self, niveau: Option<NodeId>) -> Vec<NodeId> {
        let mut v = vec![];
        let mut courant = niveau;
        while let Some(c) = courant {
            if v.contains(&c) || self.node(c).is_none() {
                break;
            }
            v.push(c);
            courant = self.parent_de(c);
        }
        v.reverse();
        v
    }

    /// Type d'un port de composant (paramètre `type`).
    pub fn type_port(&self, id: NodeId) -> PortType {
        match self.node(id).and_then(|n| n.params.get(PARAM_TYPE)) {
            Some(ParamValue::Int(v)) => type_depuis_entier(*v),
            _ => PortType::Texture,
        }
    }

    /// Nœud port (`composant.entree` si `entree`, sinon `composant.sortie`) de nom `nom` dans `c`.
    pub fn port_du_composant(&self, c: NodeId, nom: &str, entree: bool) -> Option<NodeId> {
        let kind = if entree { KIND_ENTREE } else { KIND_SORTIE };
        self.enfants(Some(c)).find(|n| n.kind == kind && n.nom == nom).map(|n| n.id)
    }

    /// Entrées du nœud `id` telles qu'il les présente (celles d'un composant dépendent de
    /// son contenu, celle d'une sortie de composant de son type).
    pub fn entrees_de(&self, id: NodeId) -> Vec<PortDef> {
        let Some(n) = self.node(id) else { return vec![] };
        match n.kind.as_str() {
            KIND_COMPOSANT => self
                .enfants(Some(id))
                .filter(|e| e.kind == KIND_ENTREE)
                .map(|e| PortDef { nom: e.nom.clone(), type_: self.type_port(e.id), optionnel: true })
                .collect(),
            KIND_SORTIE => vec![PortDef { nom: PORT_SORTIE_INTERNE.into(), type_: self.type_port(id), optionnel: true }],
            KIND_ENTREE => vec![],
            k => registry().get(k).map(|d| d.entrees.clone()).unwrap_or_default(),
        }
    }

    /// Sorties du nœud `id` telles qu'il les présente (voir [`Graph::entrees_de`]).
    pub fn sorties_de(&self, id: NodeId) -> Vec<PortDef> {
        let Some(n) = self.node(id) else { return vec![] };
        match n.kind.as_str() {
            KIND_COMPOSANT => self
                .enfants(Some(id))
                .filter(|e| e.kind == KIND_SORTIE)
                .map(|e| PortDef { nom: e.nom.clone(), type_: self.type_port(e.id), optionnel: false })
                .collect(),
            KIND_ENTREE => vec![PortDef { nom: PORT_ENTREE_INTERNE.into(), type_: self.type_port(id), optionnel: false }],
            KIND_SORTIE => vec![],
            k => registry().get(k).map(|d| d.sorties.clone()).unwrap_or_default(),
        }
    }

    /// Nœud calculé qui alimente l'entrée `to`, en suivant le lien puis les ports de
    /// composant traversés (`None` si la chaîne n'aboutit pas : entrée ou port non relié).
    pub fn source_effective(&self, to: &PortRef) -> Option<NodeId> {
        self.sortie_effective(to).map(|p| p.node)
    }

    /// Comme [`Graph::source_effective`], avec le port de sortie du nœud calculé (un nœud peut
    /// avoir plusieurs sorties, ex. `texture.video` et sa sortie « mouvement »).
    pub fn sortie_effective(&self, to: &PortRef) -> Option<PortRef> {
        let mut from = self.links().find(|l| l.to == *to)?.from.clone();
        for _ in 0..=self.nodes.len() {
            let n = self.node(from.node)?;
            match n.kind.as_str() {
                KIND_COMPOSANT => {
                    let s = self.port_du_composant(from.node, &from.port, false)?;
                    from = self.links().find(|l| l.to.node == s && l.to.port == PORT_SORTIE_INTERNE)?.from.clone();
                }
                KIND_ENTREE => {
                    let c = n.parent?;
                    from = self.links().find(|l| l.to.node == c && l.to.port == n.nom)?.from.clone();
                }
                _ => return Some(from),
            }
        }
        None
    }

    /// Comme [`Graph::entrees_effectives`], avec le port de sortie qui alimente chaque entrée.
    pub fn entrees_effectives_ports(&self, id: NodeId) -> BTreeMap<String, PortRef> {
        self.links()
            .filter(|l| l.to.node == id)
            .filter_map(|l| self.sortie_effective(&l.to).map(|s| (l.to.port.clone(), s)))
            .collect()
    }

    /// Entrées reliées du nœud `id` et le nœud calculé qui alimente chacune, ports de
    /// composant traversés (c'est le graphe aplati que voit le moteur).
    pub fn entrees_effectives(&self, id: NodeId) -> BTreeMap<String, NodeId> {
        self.links()
            .filter(|l| l.to.node == id)
            .filter_map(|l| self.source_effective(&l.to).map(|s| (l.to.port.clone(), s)))
            .collect()
    }

    /// Nœud où arrive réellement un lien vers `p` (l'entrée de composant si `p` est un port
    /// d'un composant), pour suivre le graphe aplati.
    pub(crate) fn arrivee(&self, p: &PortRef) -> NodeId {
        if self.est_composant(p.node) {
            self.port_du_composant(p.node, &p.port, true).unwrap_or(p.node)
        } else {
            p.node
        }
    }

    /// Nœud d'où part réellement un lien depuis `p` (la sortie de composant si `p` est un
    /// port d'un composant).
    pub(crate) fn depart(&self, p: &PortRef) -> NodeId {
        if self.est_composant(p.node) {
            self.port_du_composant(p.node, &p.port, false).unwrap_or(p.node)
        } else {
            p.node
        }
    }

    /// Segment de chemin d'un nœud : son nom s'il est unique à son niveau, sinon `nom#id`.
    fn segment(&self, n: &Node) -> String {
        let homonymes = self.enfants(n.parent).filter(|x| x.nom == n.nom).count();
        if homonymes == 1 && !n.nom.contains('/') && !n.nom.contains('#') {
            n.nom.clone()
        } else {
            format!("{}#{}", n.nom.replace('/', "_"), n.id.0)
        }
    }

    /// Chemin d'un nœud depuis la racine (`Composant/Nœud`), résolu par [`Graph::resoudre_chemin`].
    pub fn chemin(&self, id: NodeId) -> Option<String> {
        let n = self.node(id)?;
        let mut segments: Vec<String> =
            self.ancetres(n.parent).iter().filter_map(|c| self.node(*c)).map(|c| self.segment(c)).collect();
        segments.push(self.segment(n));
        Some(segments.join("/"))
    }

    /// Nœud désigné par un chemin `A/B/C` depuis la racine. Un segment est un nom (unique à
    /// son niveau), `#id` ou `nom#id`.
    pub fn resoudre_chemin(&self, chemin: &str) -> Result<NodeId, GraphError> {
        let mut niveau: Option<NodeId> = None;
        let mut trouve = None;
        for seg in chemin.split('/').map(str::trim).filter(|s| !s.is_empty()) {
            let id = match seg.rsplit_once('#').and_then(|(_, id)| id.parse::<u64>().ok()) {
                Some(id) => self
                    .node(NodeId(id))
                    .filter(|n| n.parent == niveau)
                    .map(|n| n.id)
                    .ok_or_else(|| GraphError::CheminIntrouvable(chemin.to_string()))?,
                None => {
                    let mut candidats = self.enfants(niveau).filter(|n| n.nom == seg);
                    let premier = candidats.next().ok_or_else(|| GraphError::CheminIntrouvable(chemin.to_string()))?;
                    if candidats.next().is_some() {
                        return Err(GraphError::CheminAmbigu(seg.to_string()));
                    }
                    premier.id
                }
            };
            trouve = Some(id);
            niveau = Some(id);
        }
        trouve.ok_or_else(|| GraphError::CheminIntrouvable(chemin.to_string()))
    }

    /// Paramètres exposés valides d'un composant : (nom affiché, nœud, définition du paramètre).
    /// Ceux dont le nœud a disparu ou est sorti du composant sont ignorés.
    pub fn parametres_exposes(&self, c: NodeId) -> Vec<(String, NodeId, ParamDef)> {
        let Some(n) = self.node(c) else { return vec![] };
        n.exposes
            .iter()
            .filter(|(_, e)| self.est_descendant(e.node, c))
            .filter_map(|(nom, e)| {
                let k = registry().get(&self.node(e.node)?.kind)?;
                Some((nom.clone(), e.node, k.parametre(&e.param)?.clone()))
            })
            .collect()
    }

    /// Nom de port libre dans `c` pour un port de type `kind`, à partir de `base`.
    pub fn nom_de_port_libre(&self, c: Option<NodeId>, kind: &str, base: &str) -> String {
        let pris = |nom: &str| c.is_some_and(|c| self.enfants(Some(c)).any(|e| e.kind == kind && e.nom == nom));
        let base = if base.trim().is_empty() { "port" } else { base };
        if !pris(base) {
            return base.to_string();
        }
        (2..).map(|i| format!("{base}{i}")).find(|n| !pris(n)).expect("nom libre")
    }

    /// Commande qui ajoute un nœud de type `kind` dans le composant `parent` (racine si
    /// `None`), avec les valeurs par défaut ; un port reçoit un nom libre.
    pub fn commande_ajouter(&self, kind: &str, position: [f32; 2], parent: Option<NodeId>) -> Result<Command, GraphError> {
        let def = registry().get(kind).ok_or_else(|| GraphError::TypeNoeudInconnu(kind.to_string()))?;
        if parent.is_none() && !est_kind_port(kind) {
            return Ok(Command::AddNode { kind: kind.into(), position, nom: None });
        }
        let nom = match kind {
            KIND_ENTREE => self.nom_de_port_libre(parent, kind, "entree"),
            KIND_SORTIE => self.nom_de_port_libre(parent, kind, "sortie"),
            _ => def.libelle.clone(),
        };
        let node = Node {
            id: self.next_node_id(),
            kind: kind.into(),
            nom,
            position,
            params: def.parametres.iter().map(|p| (p.id.clone(), p.defaut.clone())).collect(),
            liaisons: BTreeMap::new(),
            parent,
            exposes: BTreeMap::new(),
        };
        Ok(Command::RestoreNode { node, links: vec![] })
    }

    /// Contenu d'un composant prêt à enregistrer dans un fichier `*.projekt-comp` : le
    /// composant (sans parent ni position), tout son contenu et les liens internes.
    pub fn exporter_composant(&self, c: NodeId) -> Result<FichierComposant, GraphError> {
        let racine = self.node(c).ok_or(GraphError::NoeudInconnu(c))?;
        if racine.kind != KIND_COMPOSANT {
            return Err(GraphError::PasUnComposant(c));
        }
        let mut r = racine.clone();
        r.parent = None;
        r.position = [0.0, 0.0];
        let mut noeuds = vec![r];
        noeuds.extend(self.nodes().filter(|n| self.est_descendant(n.id, c)).cloned());
        let ids: BTreeSet<NodeId> = noeuds.iter().map(|n| n.id).collect();
        // Liaisons vers l'extérieur : impossibles (même niveau), mais on ne garde que l'intérieur.
        for n in &mut noeuds {
            n.liaisons.retain(|_, l| ids.contains(&l.source));
        }
        let liens = self.links().filter(|l| ids.contains(&l.from.node) && ids.contains(&l.to.node) && l.to.node != c && l.from.node != c).cloned().collect();
        Ok(FichierComposant { format: FORMAT_FICHIER.into(), version: crate::MODEL_VERSION, noeuds, liens })
    }

    // ------------------------------------------------------------------ validations

    /// Vérifie la place d'un nœud (qui n'est pas encore, ou plus, dans le graphe) : parent
    /// existant et composant, port toujours dans un composant, nom de port unique.
    pub(crate) fn verifier_place(&self, n: &Node) -> Result<(), GraphError> {
        if let Some(p) = n.parent {
            if p == n.id {
                return Err(GraphError::ParentInvalide(n.id));
            }
            match self.node(p) {
                Some(c) if c.kind == KIND_COMPOSANT => {}
                Some(_) => return Err(GraphError::PasUnComposant(p)),
                None => return Err(GraphError::NoeudInconnu(p)),
            }
        }
        if est_kind_port(&n.kind) {
            let c = n.parent.ok_or(GraphError::PortHorsComposant)?;
            if self.enfants(Some(c)).any(|e| e.id != n.id && e.kind == n.kind && e.nom == n.nom) {
                return Err(GraphError::PortExistant(n.nom.clone()));
            }
        }
        if n.kind != KIND_COMPOSANT && !n.exposes.is_empty() {
            return Err(GraphError::PasUnComposant(n.id));
        }
        if n.exposes.keys().any(|k| k.trim().is_empty()) {
            return Err(GraphError::NomVide);
        }
        Ok(())
    }

    /// Les parents de tous les nœuds forment un arbre (pas de boucle).
    pub(crate) fn verifier_arbre(&self) -> Result<(), GraphError> {
        for n in self.nodes() {
            let mut courant = n.parent;
            let mut pas = 0;
            while let Some(c) = courant {
                pas += 1;
                if c == n.id || pas > self.nodes.len() {
                    return Err(GraphError::ParentInvalide(n.id));
                }
                courant = self.parent_de(c);
            }
        }
        Ok(())
    }

    /// Liens qui touchent un port de composant `port` : liens internes du nœud port et
    /// liens externes du port correspondant du composant.
    pub(crate) fn liens_du_port(&self, port: NodeId) -> Vec<Link> {
        let Some(n) = self.node(port) else { return vec![] };
        let Some(c) = n.parent else { return vec![] };
        self.links()
            .filter(|l| {
                l.from.node == port
                    || l.to.node == port
                    || (n.kind == KIND_ENTREE && l.to.node == c && l.to.port == n.nom)
                    || (n.kind == KIND_SORTIE && l.from.node == c && l.from.port == n.nom)
            })
            .cloned()
            .collect()
    }

    // ------------------------------------------------------------------ plans

    /// Commandes primitives qui groupent `nodes` en un composant nommé `nom`. Les liens qui
    /// traversent la sélection deviennent des ports.
    pub(crate) fn plan_groupe(&self, nodes: &[NodeId], nom: Option<String>) -> Result<(Vec<Command>, NodeId), GraphError> {
        let selection: BTreeSet<NodeId> = nodes.iter().copied().collect();
        if selection.is_empty() {
            return Err(GraphError::SelectionVide);
        }
        let mut parent = None;
        for (i, id) in selection.iter().enumerate() {
            let n = self.node(*id).ok_or(GraphError::NoeudInconnu(*id))?;
            if est_kind_port(&n.kind) {
                return Err(GraphError::PortNonGroupable);
            }
            if i == 0 {
                parent = n.parent;
            } else if n.parent != parent {
                return Err(GraphError::NiveauxDifferents);
            }
        }
        // Les liaisons de paramètres ne traversent pas un composant.
        for n in self.nodes() {
            let dedans = selection.contains(&n.id);
            if n.liaisons.values().any(|l| selection.contains(&l.source) != dedans) {
                return Err(GraphError::LiaisonTraversante);
            }
        }
        let nom = nom.unwrap_or_else(|| "Composant".into());
        if nom.trim().is_empty() {
            return Err(GraphError::NomVide);
        }
        let positions: Vec<[f32; 2]> = selection.iter().filter_map(|n| self.node(*n)).map(|n| n.position).collect();
        let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in &positions {
            for k in 0..2 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        let centre = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];

        let entrants: Vec<&Link> =
            self.links().filter(|l| selection.contains(&l.to.node) && !selection.contains(&l.from.node)).collect();
        let sortants: Vec<&Link> =
            self.links().filter(|l| selection.contains(&l.from.node) && !selection.contains(&l.to.node)).collect();
        // Un port par source distincte (entrées) et par sortie interne distincte (sorties).
        let mut ports_entree: BTreeMap<PortRef, Vec<&Link>> = BTreeMap::new();
        for l in &entrants {
            ports_entree.entry(l.from.clone()).or_default().push(l);
        }
        let mut ports_sortie: BTreeMap<PortRef, Vec<&Link>> = BTreeMap::new();
        for l in &sortants {
            ports_sortie.entry(l.from.clone()).or_default().push(l);
        }

        let mut id_suivant = self.next_node_id().0;
        let mut nouvel_id = || {
            let id = NodeId(id_suivant);
            id_suivant += 1;
            id
        };
        let c = nouvel_id();
        let mut cmds: Vec<Command> = entrants.iter().chain(&sortants).map(|l| deconnecter(l)).collect();
        cmds.push(Command::RestoreNode { node: noeud_structurel(c, KIND_COMPOSANT, &nom, centre, parent, None), links: vec![] });
        cmds.push(Command::Reparent { nodes: selection.iter().copied().collect(), parent: Some(c) });

        let mut noms_pris: Vec<String> = vec![];
        let mut nom_libre = |base: &str| {
            let base = if base.is_empty() { "port" } else { base };
            let nom = std::iter::once(base.to_string())
                .chain((2..).map(|i| format!("{base}{i}")))
                .find(|n| !noms_pris.contains(n))
                .expect("nom libre");
            noms_pris.push(nom.clone());
            nom
        };
        let mut connexions = vec![];
        for (source, liens) in &ports_entree {
            let type_ = self.sorties_de(source.node).into_iter().find(|p| p.nom == source.port).map_or(PortType::Texture, |p| p.type_);
            let nom_port = nom_libre(&liens[0].to.port);
            let y = liens.iter().filter_map(|l| self.node(l.to.node)).map(|n| n.position[1]).fold(f32::MAX, f32::min);
            let e = nouvel_id();
            cmds.push(Command::RestoreNode {
                node: noeud_structurel(e, KIND_ENTREE, &nom_port, [min[0] - 260.0, y], Some(c), Some(type_)),
                links: vec![],
            });
            for l in liens {
                connexions.push(Command::Connect { from: (e, PORT_ENTREE_INTERNE.into()), to: (l.to.node, l.to.port.clone()) });
            }
            connexions.push(Command::Connect { from: (source.node, source.port.clone()), to: (c, nom_port) });
        }
        let mut noms_pris_sortie: Vec<String> = vec![];
        for (source, liens) in &ports_sortie {
            let type_ = self.sorties_de(source.node).into_iter().find(|p| p.nom == source.port).map_or(PortType::Texture, |p| p.type_);
            let base = source.port.clone();
            let nom_port = std::iter::once(base.clone())
                .chain((2..).map(|i| format!("{base}{i}")))
                .find(|n| !noms_pris_sortie.contains(n))
                .expect("nom libre");
            noms_pris_sortie.push(nom_port.clone());
            let y = self.node(source.node).map_or(centre[1], |n| n.position[1]);
            let s = nouvel_id();
            cmds.push(Command::RestoreNode {
                node: noeud_structurel(s, KIND_SORTIE, &nom_port, [max[0] + 260.0, y], Some(c), Some(type_)),
                links: vec![],
            });
            connexions.push(Command::Connect { from: (source.node, source.port.clone()), to: (s, PORT_SORTIE_INTERNE.into()) });
            for l in liens {
                connexions.push(Command::Connect { from: (c, nom_port.clone()), to: (l.to.node, l.to.port.clone()) });
            }
        }
        cmds.extend(connexions);
        Ok((cmds, c))
    }

    /// Commandes primitives qui dégroupent le composant `c` : son contenu revient au niveau
    /// du composant, les liens qui passaient par ses ports sont rétablis directement.
    pub(crate) fn plan_degroupe(&self, c: NodeId) -> Result<Vec<Command>, GraphError> {
        let comp = self.node(c).ok_or(GraphError::NoeudInconnu(c))?;
        if comp.kind != KIND_COMPOSANT {
            return Err(GraphError::PasUnComposant(c));
        }
        let parent = comp.parent;
        let enfants: Vec<&Node> = self.enfants(Some(c)).collect();
        let ports: Vec<NodeId> = enfants.iter().filter(|n| est_kind_port(&n.kind)).map(|n| n.id).collect();
        let contenu: Vec<NodeId> = enfants.iter().filter(|n| !est_kind_port(&n.kind)).map(|n| n.id).collect();

        let mut a_retirer: BTreeSet<Link> = self.links().filter(|l| l.from.node == c || l.to.node == c).cloned().collect();
        let mut reconnexions = vec![];
        for p in &ports {
            let n = self.node(*p).expect("port");
            a_retirer.extend(self.links().filter(|l| l.from.node == *p || l.to.node == *p).cloned());
            if n.kind == KIND_ENTREE {
                let source = self.links().find(|l| l.to.node == c && l.to.port == n.nom).map(|l| l.from.clone());
                if let Some(source) = source {
                    for l in self.links().filter(|l| l.from.node == *p) {
                        reconnexions.push(Command::Connect { from: (source.node, source.port.clone()), to: (l.to.node, l.to.port.clone()) });
                    }
                }
            } else {
                let source = self.links().find(|l| l.to.node == *p).map(|l| l.from.clone());
                if let Some(source) = source {
                    for l in self.links().filter(|l| l.from.node == c && l.from.port == n.nom) {
                        reconnexions.push(Command::Connect { from: (source.node, source.port.clone()), to: (l.to.node, l.to.port.clone()) });
                    }
                }
            }
        }
        let mut cmds: Vec<Command> = a_retirer.iter().map(deconnecter).collect::<Vec<_>>();
        cmds.extend(ports.iter().map(|p| Command::RemoveNode { node: *p }));
        if !contenu.is_empty() {
            cmds.push(Command::Reparent { nodes: contenu, parent });
        }
        cmds.extend(reconnexions);
        cmds.push(Command::RemoveNode { node: c });
        Ok(cmds)
    }

    /// Déplace `nodes` (de même niveau) dans `parent`, sans rien valider d'autre que la
    /// structure ; renvoie l'ancien parent.
    pub(crate) fn reparenter(&mut self, nodes: &[NodeId], parent: Option<NodeId>) -> Result<Option<NodeId>, GraphError> {
        let selection: BTreeSet<NodeId> = nodes.iter().copied().collect();
        if selection.is_empty() {
            return Err(GraphError::SelectionVide);
        }
        let mut ancien = None;
        for (i, id) in selection.iter().enumerate() {
            let n = self.node(*id).ok_or(GraphError::NoeudInconnu(*id))?;
            if est_kind_port(&n.kind) {
                return Err(GraphError::PortNonGroupable);
            }
            if i == 0 {
                ancien = n.parent;
            } else if n.parent != ancien {
                return Err(GraphError::NiveauxDifferents);
            }
        }
        if let Some(p) = parent {
            if !self.est_composant(p) {
                return Err(if self.node(p).is_some() { GraphError::PasUnComposant(p) } else { GraphError::NoeudInconnu(p) });
            }
            if selection.contains(&p) || selection.iter().any(|s| self.est_descendant(p, *s)) {
                return Err(GraphError::ParentInvalide(p));
            }
        }
        if parent == ancien {
            return Ok(ancien);
        }
        for l in self.links() {
            if selection.contains(&l.from.node) != selection.contains(&l.to.node) {
                return Err(GraphError::LienTraversant);
            }
        }
        for n in self.nodes() {
            if n.liaisons.values().any(|l| selection.contains(&l.source) != selection.contains(&n.id)) {
                return Err(GraphError::LiaisonTraversante);
            }
        }
        for id in &selection {
            self.nodes.get_mut(id).expect("nœud").parent = parent;
        }
        Ok(ancien)
    }
}

/// Vrai pour les types `composant.entree` et `composant.sortie`.
pub fn est_kind_port(kind: &str) -> bool {
    kind == KIND_ENTREE || kind == KIND_SORTIE
}

fn deconnecter(l: &Link) -> Command {
    Command::Disconnect { from: (l.from.node, l.from.port.clone()), to: (l.to.node, l.to.port.clone()) }
}

fn noeud_structurel(id: NodeId, kind: &str, nom: &str, position: [f32; 2], parent: Option<NodeId>, type_: Option<PortType>) -> Node {
    let params = match type_ {
        Some(t) => [(PARAM_TYPE.to_string(), ParamValue::Int(entier_du_type(t)))].into_iter().collect(),
        None => BTreeMap::new(),
    };
    Node { id, kind: kind.into(), nom: nom.into(), position, params, liaisons: BTreeMap::new(), parent, exposes: BTreeMap::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::History;

    fn ajout(h: &mut History, kind: &str, x: f32) -> NodeId {
        h.apply(Command::AddNode { kind: kind.into(), position: [x, 0.0], nom: None }).unwrap().created.unwrap()
    }
    fn lier(h: &mut History, de: NodeId, vers: NodeId, port: &str) {
        h.apply(Command::Connect { from: (de, "sortie".into()), to: (vers, port.into()) }).unwrap();
    }
    fn contenu(g: &Graph) -> (Vec<Node>, Vec<Link>) {
        (g.nodes().cloned().collect(), g.links().cloned().collect())
    }

    /// couleur -> flou -> mix.a ; bruit -> mix.b ; mix -> sortie ; lfo lié au flou.
    fn exemple() -> (History, [NodeId; 5]) {
        let mut h = History::new(Graph::new());
        let c = ajout(&mut h, "texture.couleur", 0.0);
        let f = ajout(&mut h, "texture.flou", 200.0);
        let b = ajout(&mut h, "texture.bruit", 0.0);
        let m = ajout(&mut h, "texture.mix", 400.0);
        let s = ajout(&mut h, "sortie.ecran", 600.0);
        lier(&mut h, c, f, "entree");
        lier(&mut h, f, m, "a");
        lier(&mut h, b, m, "b");
        lier(&mut h, m, s, "entree");
        (h, [c, f, b, m, s])
    }

    #[test]
    fn grouper_puis_degrouper_rend_le_graphe_identique() {
        let (mut h, [c, f, b, m, s]) = exemple();
        let avant = contenu(h.graph());
        let ordre_avant = h.graph().evaluation_order(&[s]).unwrap();
        let comp = h.apply(Command::Group { nodes: vec![f, m], nom: Some("Effet".into()) }).unwrap().created.unwrap();
        let g = h.graph();
        assert!(g.est_composant(comp));
        assert_eq!(g.parent_de(f), Some(comp));
        assert_eq!(g.parent_de(m), Some(comp));
        // Deux entrées (couleur et bruit), une sortie (mix).
        let entrees: Vec<_> = g.entrees_de(comp).into_iter().map(|p| p.nom).collect();
        let sorties: Vec<_> = g.sorties_de(comp).into_iter().map(|p| (p.nom, p.type_)).collect();
        assert_eq!(entrees.len(), 2, "{entrees:?}");
        assert_eq!(sorties, vec![("sortie".to_string(), PortType::Texture)]);
        // Le graphe aplati est le même : mêmes sources effectives, même ordre d'évaluation.
        assert_eq!(g.entrees_effectives(f)["entree"], c);
        assert_eq!(g.entrees_effectives(m)["b"], b);
        assert_eq!(g.entrees_effectives(s)["entree"], m);
        assert_eq!(g.evaluation_order(&[s]).unwrap(), ordre_avant);
        // Tous les nœuds (structurels compris) demandés : les structurels sont ignorés.
        let tous: Vec<NodeId> = g.nodes().map(|n| n.id).collect();
        assert!(g.evaluation_order(&tous).unwrap().iter().all(|n| !g.est_composant(*n) && !g.est_port(*n)));

        h.apply(Command::Ungroup { composant: comp }).unwrap();
        assert_eq!(contenu(h.graph()), avant);
        // Annuler le dégroupement rend le composant, annuler le groupement l'état initial.
        h.undo().unwrap();
        assert!(h.graph().est_composant(comp));
        assert_eq!(h.graph().entrees_effectives(s)["entree"], m);
        h.undo().unwrap();
        assert_eq!(contenu(h.graph()), avant);
        // Rétablir rejoue à l'identique (mêmes identifiants).
        h.redo().unwrap();
        assert!(h.graph().est_composant(comp));
        assert_eq!(h.graph().parent_de(f), Some(comp));
    }

    #[test]
    fn le_groupement_est_refuse_si_une_liaison_traverse_et_rien_ne_change() {
        let (mut h, [_, f, _, m, _]) = exemple();
        let lfo = ajout(&mut h, "canaux.constante", 0.0);
        h.apply(Command::BindParam { node: f, param: "rayon".into(), liaison: crate::Liaison::new(lfo, "valeur") }).unwrap();
        let avant = contenu(h.graph());
        let rev = h.graph().revision();
        assert_eq!(h.apply(Command::Group { nodes: vec![f, m], nom: None }).unwrap_err(), GraphError::LiaisonTraversante);
        assert_eq!(contenu(h.graph()), avant);
        assert_eq!(h.graph().revision(), rev);
        // Avec sa source, la liaison reste à l'intérieur : accepté.
        h.apply(Command::Group { nodes: vec![f, m, lfo], nom: None }).unwrap();
    }

    #[test]
    fn un_lien_entre_niveaux_et_un_cycle_a_travers_un_composant_sont_refuses() {
        let (mut h, [c, f, _, m, s]) = exemple();
        let comp = h.apply(Command::Group { nodes: vec![f], nom: None }).unwrap().created.unwrap();
        // c (racine) -> m (racine) via le composant : f est dedans, lien direct refusé.
        let r = h.apply(Command::Connect { from: (c, "sortie".into()), to: (f, "entree".into()) });
        assert!(r.is_err());
        // Sortie du composant vers sa propre source en amont : cycle.
        let r = h.apply(Command::Disconnect { from: (m, "sortie".into()), to: (s, "entree".into()) });
        assert!(r.is_ok());
        let nouveau = ajout(&mut h, "texture.mix", 0.0);
        h.apply(Command::Connect { from: (comp, "sortie".into()), to: (nouveau, "a".into()) }).unwrap();
        let entree = h.graph().entrees_de(comp)[0].nom.clone();
        // c alimente déjà le composant ; relier nouveau (en aval) à l'entrée du composant : cycle.
        h.apply(Command::Disconnect { from: (c, "sortie".into()), to: (comp, entree.clone()) }).unwrap();
        let r = h.apply(Command::Connect { from: (nouveau, "sortie".into()), to: (comp, entree) });
        assert_eq!(r.unwrap_err(), GraphError::Cycle);
    }

    #[test]
    fn renommer_un_port_renomme_ses_liens_et_changer_son_type_est_verifie() {
        let (mut h, [_, f, _, m, s]) = exemple();
        let comp = h.apply(Command::Group { nodes: vec![f, m], nom: None }).unwrap().created.unwrap();
        let port = h.graph().port_du_composant(comp, "sortie", false).unwrap();
        h.apply(Command::RenameNode { node: port, nom: "image".into() }).unwrap();
        assert!(h.graph().links().any(|l| l.from.node == comp && l.from.port == "image" && l.to.node == s));
        assert_eq!(h.graph().entrees_effectives(s)["entree"], m);
        h.undo().unwrap();
        assert!(h.graph().links().any(|l| l.from.node == comp && l.from.port == "sortie"));
        // Deux ports de même sens ne portent pas le même nom.
        let e: Vec<NodeId> = h.graph().enfants(Some(comp)).filter(|n| n.kind == KIND_ENTREE).map(|n| n.id).collect();
        let nom0 = h.graph().node(e[0]).unwrap().nom.clone();
        assert!(h.apply(Command::RenameNode { node: e[1], nom: nom0 }).is_err());
        // Un port relié ne change pas de type si ses liens deviennent incompatibles.
        let r = h.apply(Command::SetParam { node: port, param: PARAM_TYPE.into(), value: ParamValue::Int(1) });
        assert!(matches!(r, Err(GraphError::TypesIncompatibles { .. })));
        assert_eq!(h.graph().type_port(port), PortType::Texture);
        // Un port de composant ne se crée pas à la racine.
        assert_eq!(
            h.apply(Command::AddNode { kind: KIND_ENTREE.into(), position: [0.0, 0.0], nom: None }).unwrap_err(),
            GraphError::PortHorsComposant
        );
    }

    #[test]
    fn exposer_et_masquer_un_parametre_s_annulent() {
        let (mut h, [_, f, _, m, _]) = exemple();
        let comp = h.apply(Command::Group { nodes: vec![f, m], nom: None }).unwrap().created.unwrap();
        h.apply(Command::ExposeParam { composant: comp, node: f, param: "rayon".into(), nom: Some("Flou".into()) }).unwrap();
        h.apply(Command::ExposeParam { composant: comp, node: m, param: "facteur".into(), nom: None }).unwrap();
        let exp = h.graph().parametres_exposes(comp);
        assert_eq!(exp.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), vec!["Facteur", "Flou"]);
        assert!(h.apply(Command::ExposeParam { composant: comp, node: f, param: "rayon".into(), nom: Some("Autre".into()) }).is_err());
        // Un nœud hors du composant ne s'expose pas.
        let dehors = h.graph().enfants(None).find(|n| n.kind == "texture.bruit").unwrap().id;
        assert!(h.apply(Command::ExposeParam { composant: comp, node: dehors, param: "echelle".into(), nom: None }).is_err());
        h.apply(Command::HideParam { composant: comp, nom: "Flou".into() }).unwrap();
        assert_eq!(h.graph().parametres_exposes(comp).len(), 1);
        h.undo().unwrap();
        assert_eq!(h.graph().parametres_exposes(comp).len(), 2);
        h.undo().unwrap();
        h.undo().unwrap();
        assert!(h.graph().parametres_exposes(comp).is_empty());
    }

    #[test]
    fn supprimer_un_composant_emporte_son_contenu_et_l_annulation_le_rend() {
        let (mut h, [_, f, _, m, s]) = exemple();
        let comp = h.apply(Command::Group { nodes: vec![f, m], nom: None }).unwrap().created.unwrap();
        // Composant imbriqué.
        let sous = h.apply(Command::Group { nodes: vec![f], nom: Some("Sous".into()) }).unwrap().created.unwrap();
        assert_eq!(h.graph().parent_de(sous), Some(comp));
        let avant = contenu(h.graph());
        h.apply(Command::RemoveNode { node: comp }).unwrap();
        assert!(h.graph().node(f).is_none() && h.graph().node(sous).is_none() && h.graph().node(m).is_none());
        assert!(h.graph().nodes().all(|n| n.parent.is_none()));
        h.undo().unwrap();
        assert_eq!(contenu(h.graph()), avant);
        assert_eq!(h.graph().entrees_effectives(s)["entree"], m);
    }

    #[test]
    fn les_chemins_adressent_les_noeuds_dans_les_composants() {
        let (mut h, [_, f, _, m, _]) = exemple();
        let comp = h.apply(Command::Group { nodes: vec![f, m], nom: Some("Effet".into()) }).unwrap().created.unwrap();
        let g = h.graph();
        assert_eq!(g.chemin(f).unwrap(), "Effet/Flou");
        assert_eq!(g.resoudre_chemin("Effet/Flou").unwrap(), f);
        assert_eq!(g.resoudre_chemin("Effet").unwrap(), comp);
        assert_eq!(g.resoudre_chemin(&format!("Effet/#{}", m.0)).unwrap(), m);
        assert!(g.resoudre_chemin("Effet/Inconnu").is_err());
        assert!(g.resoudre_chemin("Flou").is_err());
        assert_eq!(g.ancetres(Some(comp)), vec![comp]);
        // Homonymes : le chemin prend la forme nom#id, qui se résout.
        let autre = h.apply(Command::AddNode { kind: "texture.bruit".into(), position: [0.0, 0.0], nom: Some("Effet".into()) }).unwrap().created.unwrap();
        let g = h.graph();
        assert!(matches!(g.resoudre_chemin("Effet/Flou"), Err(GraphError::CheminAmbigu(_))));
        let ch = g.chemin(f).unwrap();
        assert_eq!(ch, format!("Effet#{}/Flou", comp.0));
        assert_eq!(g.resoudre_chemin(&ch).unwrap(), f);
        assert_eq!(g.resoudre_chemin(&g.chemin(autre).unwrap()).unwrap(), autre);
    }

    #[test]
    fn un_composant_exporte_puis_importe_est_une_copie_independante() {
        let (mut h, [c, f, _, m, _]) = exemple();
        let comp = h.apply(Command::Group { nodes: vec![f, m], nom: Some("Effet".into()) }).unwrap().created.unwrap();
        h.apply(Command::ExposeParam { composant: comp, node: f, param: "rayon".into(), nom: None }).unwrap();
        let fichier = h.graph().exporter_composant(comp).unwrap();
        let relu = FichierComposant::depuis_json(&fichier.vers_json()).unwrap();
        assert_eq!(relu, fichier);
        assert_eq!(relu.nom(), "Effet");
        let (cmd, copie) = relu.commande_importer(h.graph(), [50.0, 900.0], None).unwrap();
        h.apply(cmd).unwrap();
        let g = h.graph();
        assert!(g.est_composant(copie) && copie != comp);
        assert_eq!(g.node(copie).unwrap().position, [50.0, 900.0]);
        assert_eq!(g.entrees_de(copie), g.entrees_de(comp));
        assert_eq!(g.sorties_de(copie), g.sorties_de(comp));
        // Contenu recréé avec de nouveaux identifiants, liens internes compris.
        let interne = |c: NodeId| g.nodes().filter(|n| g.est_descendant(n.id, c)).count();
        assert_eq!(interne(copie), interne(comp));
        let flou2 = g.enfants(Some(copie)).find(|n| n.kind == "texture.flou").unwrap().id;
        let exp = g.parametres_exposes(copie);
        assert_eq!(exp.len(), 1);
        assert_eq!(exp[0].1, flou2);
        // Relié, la copie suit son propre contenu.
        let e = g.entrees_de(copie).into_iter().find(|p| g.port_du_composant(copie, &p.nom, true).is_some_and(|x| g.links().any(|l| l.from.node == x && l.to.node == flou2))).unwrap().nom;
        h.apply(Command::Connect { from: (c, "sortie".into()), to: (copie, e) }).unwrap();
        assert_eq!(h.graph().entrees_effectives(flou2)["entree"], c);
        // Importer dans un composant : le composant importé y est imbriqué.
        let (cmd, dedans) = relu.commande_importer(h.graph(), [0.0, 0.0], Some(comp)).unwrap();
        h.apply(cmd).unwrap();
        assert_eq!(h.graph().parent_de(dedans), Some(comp));
        // Un fichier qui n'est pas un composant est refusé.
        assert!(FichierComposant::depuis_json("{\"format\":\"autre\",\"version\":1,\"noeuds\":[],\"liens\":[]}").is_err());
    }

    #[test]
    fn la_serialisation_reste_compatible() {
        // Sans composant : aucun champ nouveau dans le JSON (les anciens fichiers restent identiques).
        let (mut h, [_, f, _, m, _]) = exemple();
        let json = h.graph().to_json();
        assert!(!json.contains("\"parent\"") && !json.contains("\"exposes\""));
        // Avec composants : aller-retour à l'identique, structure revalidée au chargement.
        let comp = h.apply(Command::Group { nodes: vec![f, m], nom: None }).unwrap().created.unwrap();
        h.apply(Command::ExposeParam { composant: comp, node: f, param: "rayon".into(), nom: None }).unwrap();
        let json = h.graph().to_json();
        let relu = Graph::from_json(&json).unwrap();
        assert_eq!(&relu, h.graph());
        // Un parent qui n'est pas un composant est refusé au chargement.
        let casse = json.replace(&format!("\"parent\": {}", comp.0), &format!("\"parent\": {}", f.0));
        assert!(Graph::from_json(&casse).is_err());
    }
}
