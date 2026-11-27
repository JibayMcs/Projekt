//! Le graphe, ses commandes et leur application validée.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::composant::{KIND_COMPOSANT, KIND_ENTREE, KIND_SORTIE, PARAM_TYPE, ParamExpose, est_kind_port};
use crate::resolution::{RESOLUTION_HISTORIQUE, RESOLUTION_PROJET_DEFAUT, resolution_valide};
use crate::types::{ParamKind, ParamValue};
use crate::{GraphError, MODEL_VERSION, registry};

/// Identifiant stable d'un nœud (croissant, jamais réutilisé).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeId(pub u64);

/// Identifiant stable d'un commentaire ou d'un cadre (croissant, jamais réutilisé).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CommentId(pub u64);

/// Nature d'une annotation de l'éditeur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GenreCommentaire {
    /// Note de texte libre.
    Note,
    /// Cadre coloré nommé, qui regroupe visuellement les nœuds qu'il recouvre.
    Cadre,
}

/// Note ou cadre posé dans l'éditeur. N'a aucun effet sur l'évaluation du graphe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Commentaire {
    pub id: CommentId,
    pub genre: GenreCommentaire,
    /// Nom du cadre (vide pour une note).
    #[serde(default)]
    pub titre: String,
    /// Contenu d'une note.
    #[serde(default)]
    pub texte: String,
    /// Coin haut gauche, dans le repère du graphe.
    pub position: [f32; 2],
    /// Largeur et hauteur, dans le repère du graphe.
    pub taille: [f32; 2],
    /// Couleur RGBA (non prémultipliée).
    pub couleur: [u8; 4],
    /// Composant où le commentaire est posé (absent : racine du projet).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<NodeId>,
}

impl Commentaire {
    /// Nouveau commentaire (l'identifiant est attribué par le graphe à l'ajout).
    pub fn nouveau(genre: GenreCommentaire, position: [f32; 2], taille: [f32; 2]) -> Self {
        let (titre, couleur) = match genre {
            GenreCommentaire::Note => (String::new(), [250, 220, 90, 255]),
            GenreCommentaire::Cadre => ("Cadre".to_string(), [90, 150, 240, 255]),
        };
        Self { id: CommentId(0), genre, titre, texte: String::new(), position, taille, couleur, parent: None }
    }

    fn valider(&self) -> Result<(), GraphError> {
        if !self.position.iter().chain(&self.taille).all(|c| c.is_finite()) {
            return Err(GraphError::NonFinie);
        }
        if self.taille.iter().any(|c| *c < 1.0) {
            return Err(GraphError::TailleInvalide);
        }
        Ok(())
    }
}

/// Extrémité d'un lien : un port d'un nœud.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PortRef {
    pub node: NodeId,
    pub port: String,
}

/// Lien d'une sortie (`from`) vers une entrée (`to`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Link {
    pub from: PortRef,
    pub to: PortRef,
}

/// Liaison d'un paramètre numérique à un canal d'un nœud Canaux : la valeur du paramètre
/// devient `canal * echelle + decalage`, bornée par `plage` si elle est donnée. Une liaison
/// est une dépendance d'évaluation (le nœud source est évalué avant le nœud lié).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Liaison {
    /// Nœud source (qui doit avoir une sortie Canaux).
    pub source: NodeId,
    /// Nom du canal lu sur le nœud source (vérifié à l'évaluation seulement).
    pub canal: String,
    pub echelle: f32,
    pub decalage: f32,
    /// Bornes `[min, max]` appliquées après échelle et décalage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plage: Option<[f32; 2]>,
}

impl Liaison {
    pub fn new(source: NodeId, canal: &str) -> Self {
        Self { source, canal: canal.into(), echelle: 1.0, decalage: 0.0, plage: None }
    }

    /// Valeur du paramètre pour la valeur `v` du canal.
    pub fn appliquer(&self, v: f32) -> f32 {
        let x = v * self.echelle + self.decalage;
        match self.plage {
            Some([min, max]) => x.clamp(min.min(max), min.max(max)),
            None => x,
        }
    }

    fn valider(&self) -> Result<(), GraphError> {
        let finis = self.echelle.is_finite()
            && self.decalage.is_finite()
            && self.plage.is_none_or(|p| p.iter().all(|c| c.is_finite()));
        if !finis {
            return Err(GraphError::NonFinie);
        }
        if self.canal.trim().is_empty() {
            return Err(GraphError::CanalVide);
        }
        Ok(())
    }
}

/// Un nœud du graphe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: NodeId,
    pub kind: String,
    pub nom: String,
    /// Position dans l'éditeur.
    pub position: [f32; 2],
    pub params: BTreeMap<String, ParamValue>,
    /// Paramètres liés à un canal (absent des anciens fichiers).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub liaisons: BTreeMap<String, Liaison>,
    /// Composant qui contient le nœud (absent : racine du projet, et anciens fichiers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<NodeId>,
    /// Paramètres internes exposés sur ce composant, par nom affiché (composants seulement).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub exposes: BTreeMap<String, ParamExpose>,
}

/// Seule voie de modification du graphe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Command {
    AddNode { kind: String, position: [f32; 2], nom: Option<String> },
    RemoveNode { node: NodeId },
    Connect { from: (NodeId, String), to: (NodeId, String) },
    Disconnect { from: (NodeId, String), to: (NodeId, String) },
    SetParam { node: NodeId, param: String, value: ParamValue },
    MoveNode { node: NodeId, position: [f32; 2] },
    RenameNode { node: NodeId, nom: String },
    /// Change la résolution du projet (largeur, hauteur), entre 1 et `resolution::COTE_MAX`.
    SetResolution { resolution: [u32; 2] },
    /// Remplace les réglages Ableton du projet (table des scènes, noms des slots).
    SetAbleton { ableton: Ableton },
    /// Réinsère un nœud (id conservé) avec ses liens : inverse de `RemoveNode` et
    /// forme canonique de `AddNode` pour rejouer (redo) avec le même identifiant.
    RestoreNode { node: Node, links: Vec<Link> },
    /// Lie (ou relie) un paramètre numérique à un canal d'un nœud Canaux. L'existence du
    /// canal n'est vérifiée qu'à l'évaluation.
    BindParam { node: NodeId, param: String, liaison: Liaison },
    /// Supprime la liaison d'un paramètre (la valeur de base reprend la main).
    UnbindParam { node: NodeId, param: String },
    /// Ajoute une note ou un cadre (l'identifiant du commentaire donné est ignoré).
    AddComment { commentaire: Commentaire },
    /// Réinsère un commentaire (id conservé) : inverse de `RemoveComment` et forme
    /// canonique de `AddComment` pour rejouer.
    RestoreComment { commentaire: Commentaire },
    RemoveComment { id: CommentId },
    /// Remplace un commentaire existant (même id) : texte, couleur, position, taille.
    UpdateComment { commentaire: Commentaire },
    /// Déplace des nœuds d'un même niveau dans le composant `parent` (racine si `None`).
    /// Refusé si un lien ou une liaison de paramètre traverserait la frontière.
    Reparent { nodes: Vec<NodeId>, parent: Option<NodeId> },
    /// Groupe des nœuds d'un même niveau en un nouveau composant : les liens qui traversent
    /// la sélection deviennent des ports (une entrée par source, une sortie par sortie
    /// interne reliée à l'extérieur). Rejoué sous forme de lot de commandes primitives.
    Group { nodes: Vec<NodeId>, nom: Option<String> },
    /// Dégroupe un composant : son contenu revient à son niveau, les liens qui passaient
    /// par ses ports sont rétablis directement, le composant et ses ports disparaissent.
    Ungroup { composant: NodeId },
    /// Expose le paramètre `param` du nœud `node` (contenu dans le composant) sur le
    /// composant, sous le nom `nom` (libellé du paramètre par défaut).
    ExposeParam { composant: NodeId, node: NodeId, param: String, nom: Option<String> },
    /// Retire un paramètre exposé du composant (le paramètre interne ne change pas).
    HideParam { composant: NodeId, nom: String },
    /// Lot atomique : tout ou rien.
    Batch(Vec<Command>),
}

/// Résultat d'une commande appliquée.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    /// Commande qui annule exactement celle-ci.
    pub inverse: Command,
    /// Forme rejouable à l'identique (les `AddNode` y portent leur id).
    pub forward: Command,
    /// Nœud créé par un `AddNode` (le dernier du lot, le cas échéant).
    pub created: Option<NodeId>,
    /// Nœuds touchés (modifiés, ajoutés, supprimés ou dont un lien a changé).
    pub touched: Vec<NodeId>,
    /// Révision du graphe après la commande.
    pub revision: u64,
}

/// Réglages Ableton du projet, absents des anciens fichiers : table des scènes (commande
/// `scene` du Master Projekt Link) et nom donné à chaque slot.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Ableton {
    /// Fichiers `.projekt` des scènes, relatifs au dossier du projet. La scène n (1 à 16) est
    /// l'entrée n - 1 ; une entrée vide ne désigne aucune scène.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<String>,
    /// Nom de chaque slot (1 à 16), affiché dans l'état Ableton de l'interface.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub noms_slots: BTreeMap<u8, String>,
}

impl Ableton {
    /// Nombre maximal de scènes (commande `scene` : 1 à 16).
    pub const SCENES_MAX: usize = 16;

    /// Chemin relatif de la scène n (1 à 16), s'il y en a un.
    pub fn scene(&self, n: u8) -> Option<&str> {
        let i = (n as usize).checked_sub(1)?;
        self.scenes.get(i).map(String::as_str).filter(|s| !s.trim().is_empty())
    }

    /// Nom du slot (1 à 16), s'il est renseigné.
    pub fn nom_slot(&self, slot: u8) -> Option<&str> {
        self.noms_slots.get(&slot).map(String::as_str).filter(|s| !s.trim().is_empty())
    }

    /// Vrai si rien n'est réglé (le fichier n'a alors pas de champ `ableton`).
    pub fn est_vide(&self) -> bool {
        self.scenes.is_empty() && self.noms_slots.is_empty()
    }
}

/// Le graphe de nœuds : une donnée sérialisable.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Graph {
    pub version: u32,
    next_id: u64,
    pub(crate) nodes: BTreeMap<NodeId, Node>,
    links: BTreeSet<Link>,
    /// Résolution du projet : celle des nœuds Texture en mode « Projet », et des nœuds en
    /// mode « Héritée » sans entrée reliée. Absente des anciens fichiers : elle vaut alors
    /// [`RESOLUTION_HISTORIQUE`], la résolution avec laquelle ils ont été conçus.
    #[serde(default = "resolution_historique")]
    resolution: [u32; 2],
    /// Notes et cadres de l'éditeur (absents des anciens fichiers).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    commentaires: BTreeMap<CommentId, Commentaire>,
    #[serde(default = "un", skip_serializing_if = "est_un")]
    next_comment: u64,
    /// Table des scènes et noms des slots Ableton (absents des anciens fichiers).
    #[serde(default, skip_serializing_if = "Ableton::est_vide")]
    ableton: Ableton,
    #[serde(skip)]
    revision: u64,
}

impl PartialEq for Graph {
    /// Égalité sur les données (la révision et le journal sont de l'état d'exécution).
    fn eq(&self, o: &Self) -> bool {
        self.version == o.version
            && self.next_id == o.next_id
            && self.nodes == o.nodes
            && self.links == o.links
            && self.resolution == o.resolution
            && self.commentaires == o.commentaires
            && self.next_comment == o.next_comment
            && self.ableton == o.ableton
    }
}

impl Default for Graph {
    fn default() -> Self {
        Self::new()
    }
}

// Rétroaction : pas de cycle pour l'instant. Plus tard, un nœud de rétroaction explicite
// (lecture de l'image précédente) pourra fermer une boucle ; `Connect` l'exemptera alors.

impl Graph {
    pub fn new() -> Self {
        Self {
            version: MODEL_VERSION,
            next_id: 1,
            nodes: BTreeMap::new(),
            links: BTreeSet::new(),
            resolution: RESOLUTION_PROJET_DEFAUT,
            commentaires: BTreeMap::new(),
            next_comment: 1,
            ableton: Ableton::default(),
            revision: 0,
        }
    }

    /// Résolution du projet (largeur, hauteur).
    pub fn resolution(&self) -> [u32; 2] {
        self.resolution
    }

    /// Réglages Ableton du projet (table des scènes, noms des slots).
    pub fn ableton(&self) -> &Ableton {
        &self.ableton
    }

    /// Identifiant que recevra le prochain nœud ajouté (pour préparer un lot qui en crée
    /// plusieurs et les relie, avec `RestoreNode`).
    pub fn next_node_id(&self) -> NodeId {
        NodeId(self.next_id)
    }
    /// Identifiant que recevra le prochain commentaire ajouté.
    pub fn next_comment_id(&self) -> CommentId {
        CommentId(self.next_comment)
    }
    pub fn commentaire(&self, id: CommentId) -> Option<&Commentaire> {
        self.commentaires.get(&id)
    }
    pub fn commentaires(&self) -> impl Iterator<Item = &Commentaire> {
        self.commentaires.values()
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }
    pub fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.nodes.values()
    }
    pub fn links(&self) -> impl Iterator<Item = &Link> {
        self.links.iter()
    }
    /// Numéro de révision, incrémenté à chaque commande qui réussit.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("graphe sérialisable")
    }

    /// Recharge un graphe et vérifie sa cohérence.
    pub fn from_json(json: &str) -> Result<Self, GraphError> {
        let mut g: Graph = serde_json::from_str(json).map_err(|e| GraphError::Json(e.to_string()))?;
        if g.version == 0 || g.version > MODEL_VERSION {
            return Err(GraphError::VersionNonSupportee(g.version));
        }
        if !resolution_valide(g.resolution) {
            return Err(GraphError::ResolutionInvalide(g.resolution));
        }
        for (cle, n) in &g.nodes {
            if n.id != *cle {
                return Err(GraphError::IdentifiantIncoherent(*cle));
            }
        }
        if let Some(max) = g.nodes.keys().next_back().map(|k| k.0)
            && g.next_id <= max
        {
            return Err(GraphError::CompteurIncoherent { suivant: g.next_id, max });
        }
        for (cle, c) in &g.commentaires {
            if c.id != *cle {
                return Err(GraphError::CommentaireIncoherent(*cle));
            }
            c.valider()?;
        }
        if let Some(max) = g.commentaires.keys().next_back().map(|k| k.0)
            && g.next_comment <= max
        {
            return Err(GraphError::CompteurIncoherent { suivant: g.next_comment, max });
        }
        g.verifier_arbre()?;
        for n in g.nodes.values() {
            g.verifier_place(n)?;
        }
        for n in g.nodes.values() {
            if n.nom.trim().is_empty() {
                return Err(GraphError::NomVide);
            }
            let def = registry().get(&n.kind).ok_or_else(|| GraphError::TypeNoeudInconnu(n.kind.clone()))?;
            for (k, v) in &n.params {
                let pd = def
                    .parametre(k)
                    .ok_or_else(|| GraphError::ParametreInconnu { kind: n.kind.clone(), param: k.clone() })?;
                pd.valider(v)?;
            }
        }
        // Les liens sont revalidés un à un contre ceux déjà acceptés.
        let a_valider = std::mem::take(&mut g.links);
        for l in a_valider {
            g.check_link(&l.from, &l.to)?;
            g.links.insert(l);
        }
        // Les liaisons aussi, une à une (types, source, cycle).
        let mut liaisons = vec![];
        for n in g.nodes.values_mut() {
            for (p, l) in std::mem::take(&mut n.liaisons) {
                liaisons.push((n.id, p, l));
            }
        }
        for (id, p, l) in liaisons {
            g.check_liaison(id, &p, &l)?;
            g.nodes.get_mut(&id).expect("nœud").liaisons.insert(p, l);
        }
        Ok(g)
    }

    /// Applique une commande après validation complète ; renvoie son inverse.
    /// En cas d'erreur, le graphe est inchangé. Interne au crate : hors du crate, toute
    /// modification passe par [`crate::History`], unique API publique de commandes.
    pub(crate) fn apply(&mut self, cmd: Command) -> Result<Applied, GraphError> {
        let composite = matches!(
            cmd,
            Command::Batch(_) | Command::RestoreNode { .. } | Command::RemoveNode { .. } | Command::Group { .. } | Command::Ungroup { .. }
        );
        let sauvegarde = composite.then(|| self.clone());
        match self.exec(cmd) {
            Ok(mut a) => {
                a.touched.sort();
                a.touched.dedup();
                self.revision += 1;
                a.revision = self.revision;
                Ok(a)
            }
            Err(e) => {
                if let Some(s) = sauvegarde {
                    *self = s;
                }
                Err(e)
            }
        }
    }

    fn exec(&mut self, cmd: Command) -> Result<Applied, GraphError> {
        let mut created = None;
        let (forward, inverse, touched) = match cmd {
            Command::AddNode { kind, position, nom } => {
                check_pos(position)?;
                let def = registry().get(&kind).ok_or_else(|| GraphError::TypeNoeudInconnu(kind.clone()))?;
                if est_kind_port(&kind) {
                    return Err(GraphError::PortHorsComposant);
                }
                let nom = nom.unwrap_or_else(|| def.libelle.clone());
                if nom.trim().is_empty() {
                    return Err(GraphError::NomVide);
                }
                let id = NodeId(self.next_id);
                if self.nodes.contains_key(&id) {
                    return Err(GraphError::NoeudExistant(id));
                }
                self.next_id += 1;
                let params = def.parametres.iter().map(|p| (p.id.clone(), p.defaut.clone())).collect();
                let node =
                    Node { id, kind, nom, position, params, liaisons: BTreeMap::new(), parent: None, exposes: BTreeMap::new() };
                self.nodes.insert(id, node.clone());
                created = Some(id);
                (Command::RestoreNode { node, links: vec![] }, Command::RemoveNode { node: id }, vec![id])
            }
            Command::RestoreNode { node, links } => {
                let id = node.id;
                if self.nodes.contains_key(&id) {
                    return Err(GraphError::NoeudExistant(id));
                }
                if node.nom.trim().is_empty() {
                    return Err(GraphError::NomVide);
                }
                let def = registry().get(&node.kind).ok_or_else(|| GraphError::TypeNoeudInconnu(node.kind.clone()))?;
                check_pos(node.position)?;
                for (k, v) in &node.params {
                    let pd = def
                        .parametre(k)
                        .ok_or_else(|| GraphError::ParametreInconnu { kind: node.kind.clone(), param: k.clone() })?;
                    pd.valider(v)?;
                }
                self.verifier_place(&node)?;
                created = Some(id);
                self.next_id = self.next_id.max(id.0 + 1);
                let mut sans_liaisons = node.clone();
                sans_liaisons.liaisons.clear();
                self.nodes.insert(id, sans_liaisons);
                let mut touched = vec![id];
                for l in &links {
                    self.check_link(&l.from, &l.to)?;
                    self.links.insert(l.clone());
                    touched.push(l.from.node);
                    touched.push(l.to.node);
                }
                for (p, l) in &node.liaisons {
                    self.check_liaison(id, p, l)?;
                    self.nodes.get_mut(&id).expect("nœud").liaisons.insert(p.clone(), l.clone());
                    touched.push(l.source);
                }
                (Command::RestoreNode { node, links }, Command::RemoveNode { node: id }, touched)
            }
            Command::RemoveNode { node } => {
                if !self.nodes.contains_key(&node) {
                    return Err(GraphError::NoeudInconnu(node));
                }
                // Un composant emporte son contenu (et le rétablit à l'annulation).
                let mut touched = vec![node];
                let mut contenu = vec![];
                let enfants: Vec<NodeId> = self.enfants(Some(node)).map(|n| n.id).collect();
                for e in enfants {
                    let a = self.exec(Command::RemoveNode { node: e })?;
                    contenu.push(a.inverse);
                    touched.extend(a.touched);
                }
                // Un port de composant emporte aussi les liens extérieurs de son port.
                let liens: Vec<Link> = if self.est_port(node) {
                    self.liens_du_port(node)
                } else {
                    self.links.iter().filter(|l| l.from.node == node || l.to.node == node).cloned().collect()
                };
                let n = self.nodes.remove(&node).expect("nœud");
                for l in &liens {
                    self.links.remove(l);
                    touched.push(l.from.node);
                    touched.push(l.to.node);
                }
                // Les liaisons d'autres nœuds vers celui-ci disparaissent avec lui.
                let mut orphelines = vec![];
                for autre in self.nodes.values_mut() {
                    let sources: Vec<String> =
                        autre.liaisons.iter().filter(|(_, l)| l.source == node).map(|(p, _)| p.clone()).collect();
                    for p in sources {
                        let l = autre.liaisons.remove(&p).expect("liaison");
                        orphelines.push(Command::BindParam { node: autre.id, param: p, liaison: l });
                        touched.push(autre.id);
                    }
                }
                let restaure = Command::RestoreNode { node: n, links: liens };
                let inverse = if orphelines.is_empty() && contenu.is_empty() {
                    restaure
                } else {
                    let mut v = vec![restaure];
                    contenu.reverse();
                    v.extend(contenu);
                    v.extend(orphelines);
                    Command::Batch(v)
                };
                (Command::RemoveNode { node }, inverse, touched)
            }
            Command::Connect { from, to } => {
                self.check_link(&pref(&from), &pref(&to))?;
                self.links.insert(Link { from: pref(&from), to: pref(&to) });
                let t = vec![from.0, to.0];
                (Command::Connect { from: from.clone(), to: to.clone() }, Command::Disconnect { from, to }, t)
            }
            Command::Disconnect { from, to } => {
                let l = Link { from: pref(&from), to: pref(&to) };
                if !self.links.remove(&l) {
                    return Err(GraphError::LienIntrouvable);
                }
                let t = vec![from.0, to.0];
                (Command::Disconnect { from: from.clone(), to: to.clone() }, Command::Connect { from, to }, t)
            }
            Command::SetParam { node, param, value } => {
                let n = self.nodes.get_mut(&node).ok_or(GraphError::NoeudInconnu(node))?;
                let def = registry().get(&n.kind).ok_or_else(|| GraphError::TypeNoeudInconnu(n.kind.clone()))?;
                let pd = def
                    .parametre(&param)
                    .ok_or_else(|| GraphError::ParametreInconnu { kind: n.kind.clone(), param: param.clone() })?;
                pd.valider(&value)?;
                let port = est_kind_port(&n.kind) && param == PARAM_TYPE;
                let ancien = n.params.insert(param.clone(), value.clone()).unwrap_or_else(|| pd.defaut.clone());
                // Changer le type d'un port de composant : ses liens doivent rester compatibles.
                if port {
                    for l in self.liens_du_port(node) {
                        let (de, vers) = (self.port_def(&l.from, true)?, self.port_def(&l.to, false)?);
                        if de != vers {
                            self.nodes.get_mut(&node).expect("nœud").params.insert(param.clone(), ancien);
                            return Err(GraphError::TypesIncompatibles { de, vers });
                        }
                    }
                }
                (
                    Command::SetParam { node, param: param.clone(), value },
                    Command::SetParam { node, param, value: ancien },
                    vec![node],
                )
            }
            Command::BindParam { node, param, liaison } => {
                self.check_liaison(node, &param, &liaison)?;
                let n = self.nodes.get_mut(&node).ok_or(GraphError::NoeudInconnu(node))?;
                let ancienne = n.liaisons.insert(param.clone(), liaison.clone());
                let inverse = match ancienne {
                    Some(l) => Command::BindParam { node, param: param.clone(), liaison: l },
                    None => Command::UnbindParam { node, param: param.clone() },
                };
                let touched = vec![node, liaison.source];
                (Command::BindParam { node, param, liaison }, inverse, touched)
            }
            Command::UnbindParam { node, param } => {
                let n = self.nodes.get_mut(&node).ok_or(GraphError::NoeudInconnu(node))?;
                let l = n.liaisons.remove(&param).ok_or_else(|| GraphError::LiaisonIntrouvable(param.clone()))?;
                let touched = vec![node, l.source];
                (Command::UnbindParam { node, param: param.clone() }, Command::BindParam { node, param, liaison: l }, touched)
            }
            Command::MoveNode { node, position } => {
                check_pos(position)?;
                let n = self.nodes.get_mut(&node).ok_or(GraphError::NoeudInconnu(node))?;
                let ancienne = std::mem::replace(&mut n.position, position);
                (Command::MoveNode { node, position }, Command::MoveNode { node, position: ancienne }, vec![node])
            }
            Command::RenameNode { node, nom } => {
                if nom.trim().is_empty() {
                    return Err(GraphError::NomVide);
                }
                let n = self.nodes.get(&node).ok_or(GraphError::NoeudInconnu(node))?.clone();
                let mut touched = vec![node];
                if est_kind_port(&n.kind) && n.nom != nom {
                    // Le nom d'un port de composant est celui du port : ses liens extérieurs suivent.
                    let mut renomme = n.clone();
                    renomme.nom = nom.clone();
                    self.verifier_place(&renomme)?;
                    let c = n.parent.expect("port dans un composant");
                    let exterieurs: Vec<Link> = self
                        .links
                        .iter()
                        .filter(|l| {
                            (n.kind == KIND_ENTREE && l.to.node == c && l.to.port == n.nom)
                                || (n.kind == KIND_SORTIE && l.from.node == c && l.from.port == n.nom)
                        })
                        .cloned()
                        .collect();
                    for mut l in exterieurs {
                        self.links.remove(&l);
                        if n.kind == KIND_ENTREE { l.to.port = nom.clone() } else { l.from.port = nom.clone() }
                        touched.push(l.from.node);
                        touched.push(l.to.node);
                        self.links.insert(l);
                    }
                }
                let ancien = std::mem::replace(&mut self.nodes.get_mut(&node).expect("nœud").nom, nom.clone());
                (Command::RenameNode { node, nom }, Command::RenameNode { node, nom: ancien }, touched)
            }
            Command::SetResolution { resolution } => {
                if !resolution_valide(resolution) {
                    return Err(GraphError::ResolutionInvalide(resolution));
                }
                let ancienne = std::mem::replace(&mut self.resolution, resolution);
                // Tous les nœuds peuvent dépendre de la résolution du projet.
                let touched = self.nodes.keys().copied().collect();
                (Command::SetResolution { resolution }, Command::SetResolution { resolution: ancienne }, touched)
            }
            Command::SetAbleton { ableton } => {
                // Rien ne dépend de ces réglages dans le graphe : aucun nœud n'est touché.
                let ancien = std::mem::replace(&mut self.ableton, ableton.clone());
                (Command::SetAbleton { ableton }, Command::SetAbleton { ableton: ancien }, Vec::new())
            }
            Command::AddComment { mut commentaire } => {
                commentaire.id = CommentId(self.next_comment);
                self.exec(Command::RestoreComment { commentaire })?.into_parts()
            }
            Command::RestoreComment { commentaire } => {
                commentaire.valider()?;
                let id = commentaire.id;
                if self.commentaires.contains_key(&id) {
                    return Err(GraphError::CommentaireExistant(id));
                }
                self.next_comment = self.next_comment.max(id.0 + 1);
                self.commentaires.insert(id, commentaire.clone());
                (Command::RestoreComment { commentaire }, Command::RemoveComment { id }, vec![])
            }
            Command::RemoveComment { id } => {
                let c = self.commentaires.remove(&id).ok_or(GraphError::CommentaireInconnu(id))?;
                (Command::RemoveComment { id }, Command::RestoreComment { commentaire: c }, vec![])
            }
            Command::UpdateComment { commentaire } => {
                commentaire.valider()?;
                let id = commentaire.id;
                let ancien = self.commentaires.get_mut(&id).ok_or(GraphError::CommentaireInconnu(id))?;
                let ancien = std::mem::replace(ancien, commentaire.clone());
                (Command::UpdateComment { commentaire }, Command::UpdateComment { commentaire: ancien }, vec![])
            }
            Command::Reparent { nodes, parent } => {
                let ancien = self.reparenter(&nodes, parent)?;
                let touched = nodes.clone();
                (Command::Reparent { nodes: nodes.clone(), parent }, Command::Reparent { nodes, parent: ancien }, touched)
            }
            Command::Group { nodes, nom } => {
                let (plan, c) = self.plan_groupe(&nodes, nom)?;
                let a = self.exec(Command::Batch(plan))?;
                created = Some(c);
                a.into_parts()
            }
            Command::Ungroup { composant } => {
                let plan = self.plan_degroupe(composant)?;
                self.exec(Command::Batch(plan))?.into_parts()
            }
            Command::ExposeParam { composant, node, param, nom } => {
                let c = self.nodes.get(&composant).ok_or(GraphError::NoeudInconnu(composant))?;
                if c.kind != KIND_COMPOSANT {
                    return Err(GraphError::PasUnComposant(composant));
                }
                if !self.est_descendant(node, composant) {
                    return Err(GraphError::NoeudInconnu(node));
                }
                let n = self.nodes.get(&node).ok_or(GraphError::NoeudInconnu(node))?;
                let def = registry().get(&n.kind).ok_or_else(|| GraphError::TypeNoeudInconnu(n.kind.clone()))?;
                let pd = def
                    .parametre(&param)
                    .ok_or_else(|| GraphError::ParametreInconnu { kind: n.kind.clone(), param: param.clone() })?;
                let nom = nom.unwrap_or_else(|| pd.libelle.clone());
                if nom.trim().is_empty() {
                    return Err(GraphError::NomVide);
                }
                let c = self.nodes.get_mut(&composant).expect("composant");
                if c.exposes.contains_key(&nom) || c.exposes.values().any(|e| e.node == node && e.param == param) {
                    return Err(GraphError::ParametreDejaExpose);
                }
                c.exposes.insert(nom.clone(), ParamExpose { node, param: param.clone() });
                (
                    Command::ExposeParam { composant, node, param, nom: Some(nom.clone()) },
                    Command::HideParam { composant, nom },
                    vec![composant],
                )
            }
            Command::HideParam { composant, nom } => {
                let c = self.nodes.get_mut(&composant).ok_or(GraphError::NoeudInconnu(composant))?;
                let e = c.exposes.remove(&nom).ok_or_else(|| GraphError::ExpositionIntrouvable(nom.clone()))?;
                (
                    Command::HideParam { composant, nom: nom.clone() },
                    Command::ExposeParam { composant, node: e.node, param: e.param, nom: Some(nom) },
                    vec![composant],
                )
            }
            Command::Batch(cmds) => {
                let (mut fw, mut inv, mut touched) = (vec![], vec![], vec![]);
                for c in cmds {
                    let a = self.exec(c)?;
                    fw.push(a.forward);
                    inv.push(a.inverse);
                    touched.extend(a.touched);
                    if a.created.is_some() {
                        created = a.created;
                    }
                }
                inv.reverse();
                (Command::Batch(fw), Command::Batch(inv), touched)
            }
        };
        Ok(Applied { inverse, forward, created, touched, revision: self.revision })
    }

    /// Valide un lien : ports existants, sens, types, entrée libre, pas de cycle.
    fn check_link(&self, from: &PortRef, to: &PortRef) -> Result<(), GraphError> {
        let sortie = self.port_def(from, true)?;
        let entree = self.port_def(to, false)?;
        if sortie != entree {
            return Err(GraphError::TypesIncompatibles { de: sortie, vers: entree });
        }
        if self.links.iter().any(|l| l.to == *to) {
            return Err(GraphError::EntreeOccupee { node: to.node, port: to.port.clone() });
        }
        if self.parent_de(from.node) != self.parent_de(to.node) {
            return Err(GraphError::NiveauxDifferents);
        }
        // Cycle dans le graphe aplati : à travers les ports de composant.
        if from.node == to.node || self.atteint(self.arrivee(to), self.depart(from)) {
            return Err(GraphError::Cycle);
        }
        Ok(())
    }

    /// Valide la liaison du paramètre `param` de `node` : nœud et paramètre existants,
    /// paramètre numérique, source avec une sortie Canaux, pas de cycle.
    fn check_liaison(&self, node: NodeId, param: &str, l: &Liaison) -> Result<(), GraphError> {
        l.valider()?;
        let n = self.nodes.get(&node).ok_or(GraphError::NoeudInconnu(node))?;
        let def = registry().get(&n.kind).ok_or_else(|| GraphError::TypeNoeudInconnu(n.kind.clone()))?;
        let pd = def
            .parametre(param)
            .ok_or_else(|| GraphError::ParametreInconnu { kind: n.kind.clone(), param: param.to_string() })?;
        if !matches!(pd.type_, ParamKind::Float | ParamKind::Int | ParamKind::Vec2 | ParamKind::Vec3 | ParamKind::Couleur) {
            return Err(GraphError::ParametreNonLiable(param.to_string()));
        }
        let src = self.nodes.get(&l.source).ok_or(GraphError::NoeudInconnu(l.source))?;
        if src.parent != n.parent {
            return Err(GraphError::NiveauxDifferents);
        }
        let sdef = registry().get(&src.kind).ok_or_else(|| GraphError::TypeNoeudInconnu(src.kind.clone()))?;
        if !sdef.sorties.iter().any(|s| s.type_ == crate::PortType::Canaux) {
            return Err(GraphError::SourceSansCanaux(l.source));
        }
        // La liaison ajoute l'arête source -> node : cycle si node atteint déjà source.
        if l.source == node || self.atteint(node, l.source) {
            return Err(GraphError::Cycle);
        }
        Ok(())
    }

    /// Nœuds calculés dont `n` dépend, ports de composant traversés : sources effectives de
    /// ses entrées et sources de ses liaisons de paramètres.
    fn amont(&self, n: NodeId) -> Vec<NodeId> {
        let mut v: Vec<NodeId> = self.entrees_effectives(n).into_values().collect();
        if let Some(noeud) = self.nodes.get(&n) {
            v.extend(noeud.liaisons.values().map(|l| l.source));
        }
        v
    }

    /// Nœuds qui dépendent directement de `n` dans le graphe aplati : cibles de ses liens
    /// sortants (l'entrée de composant correspondante quand la cible est un composant),
    /// cibles extérieures d'une sortie de composant, et nœuds liés à lui.
    fn aval(&self, n: NodeId) -> Vec<NodeId> {
        let mut v: Vec<NodeId> = self.links.iter().filter(|l| l.from.node == n).map(|l| self.arrivee(&l.to)).collect();
        if let Some(noeud) = self.nodes.get(&n)
            && noeud.kind == KIND_SORTIE
            && let Some(c) = noeud.parent
        {
            v.extend(self.links.iter().filter(|l| l.from.node == c && l.from.port == noeud.nom).map(|l| self.arrivee(&l.to)));
        }
        v.extend(self.nodes.values().filter(|x| x.liaisons.values().any(|l| l.source == n)).map(|x| x.id));
        v
    }

    fn port_def(&self, p: &PortRef, sortie: bool) -> Result<crate::PortType, GraphError> {
        let n = self.nodes.get(&p.node).ok_or(GraphError::NoeudInconnu(p.node))?;
        registry().get(&n.kind).ok_or_else(|| GraphError::TypeNoeudInconnu(n.kind.clone()))?;
        let ports = if sortie { self.sorties_de(p.node) } else { self.entrees_de(p.node) };
        ports
            .into_iter()
            .find(|d| d.nom == p.port)
            .map(|d| d.type_)
            .ok_or_else(|| GraphError::PortInconnu { node: p.node, port: p.port.clone() })
    }

    /// Vrai si `cible` est atteignable depuis `depart` en suivant les liens vers l'aval.
    fn atteint(&self, depart: NodeId, cible: NodeId) -> bool {
        let mut vus = BTreeSet::new();
        let mut pile = vec![depart];
        while let Some(n) = pile.pop() {
            if n == cible {
                return true;
            }
            if vus.insert(n) {
                pile.extend(self.aval(n));
            }
        }
        false
    }

    /// Ordre topologique (amont d'abord) des nœuds calculés nécessaires aux nœuds de sortie
    /// donnés. Les nœuds structurels (composants et leurs ports) n'y figurent jamais : les
    /// liens sont suivis à travers eux.
    pub fn evaluation_order(&self, sorties: &[NodeId]) -> Result<Vec<NodeId>, GraphError> {
        // 0 = en cours, 1 = terminé
        fn visite(g: &Graph, n: NodeId, etat: &mut BTreeMap<NodeId, u8>, ordre: &mut Vec<NodeId>) -> Result<(), GraphError> {
            if !g.nodes.contains_key(&n) {
                return Err(GraphError::NoeudInconnu(n));
            }
            match etat.get(&n) {
                Some(1) => return Ok(()),
                Some(_) => return Err(GraphError::Cycle),
                None => {}
            }
            etat.insert(n, 0);
            let amont = g.amont(n);
            for a in amont {
                visite(g, a, etat, ordre)?;
            }
            etat.insert(n, 1);
            ordre.push(n);
            Ok(())
        }
        let (mut etat, mut ordre) = (BTreeMap::new(), vec![]);
        for &s in sorties {
            if self.nodes.get(&s).is_some_and(|n| registry().get(&n.kind).is_some_and(|d| d.structurel)) {
                continue;
            }
            visite(self, s, &mut etat, &mut ordre)?;
        }
        Ok(ordre)
    }
}

impl Applied {
    fn into_parts(self) -> (Command, Command, Vec<NodeId>) {
        (self.forward, self.inverse, self.touched)
    }
}

fn un() -> u64 {
    1
}

fn est_un(n: &u64) -> bool {
    *n == 1
}

fn resolution_historique() -> [u32; 2] {
    RESOLUTION_HISTORIQUE
}

fn pref(p: &(NodeId, String)) -> PortRef {
    PortRef { node: p.0, port: p.1.clone() }
}

fn check_pos(p: [f32; 2]) -> Result<(), GraphError> {
    if p.iter().all(|c| c.is_finite()) { Ok(()) } else { Err(GraphError::NonFinie) }
}

#[cfg(test)]
mod tests_ableton {
    use super::*;

    fn reglages() -> Ableton {
        Ableton {
            scenes: vec!["scenes/intro.projekt".into(), String::new(), "scenes/drop.projekt".into()],
            noms_slots: BTreeMap::from([(1, "Kick".to_string()), (2, "  ".to_string())]),
        }
    }

    #[test]
    fn la_scene_n_est_l_entree_n_moins_un() {
        let a = reglages();
        assert_eq!(a.scene(1), Some("scenes/intro.projekt"));
        assert_eq!(a.scene(2), None, "entrée vide : aucune scène");
        assert_eq!(a.scene(3), Some("scenes/drop.projekt"));
        assert_eq!(a.scene(0), None);
        assert_eq!(a.scene(4), None);
        assert_eq!(a.nom_slot(1), Some("Kick"));
        assert_eq!(a.nom_slot(2), None, "nom blanc : ignoré");
    }

    #[test]
    fn un_graphe_sans_reglages_ne_les_ecrit_pas() {
        let g = Graph::new();
        assert!(!g.to_json().contains("ableton"));
        let vieux = Graph::from_json(&g.to_json()).unwrap();
        assert!(vieux.ableton().est_vide());
    }

    #[test]
    fn les_reglages_font_l_aller_retour_json() {
        let mut g = Graph::new();
        g.apply(Command::SetAbleton { ableton: reglages() }).unwrap();
        let json = g.to_json();
        let relu = Graph::from_json(&json).unwrap();
        assert_eq!(relu.ableton(), &reglages());
        assert_eq!(relu, g);
    }

    #[test]
    fn une_commande_se_defait_et_se_rejoue() {
        let mut g = Graph::new();
        let a = g.apply(Command::SetAbleton { ableton: reglages() }).unwrap();
        assert!(a.touched.is_empty());
        g.apply(a.inverse.clone()).unwrap();
        assert!(g.ableton().est_vide());
        g.apply(a.forward.clone()).unwrap();
        assert_eq!(g.ableton(), &reglages());
    }
}
