//! Commandes du lot `apply_commands` : un JSON simple côté MCP, traduit en [`Command`] du
//! modèle, validé à blanc sur une copie de l'historique, puis appliqué d'un bloc.

use std::collections::BTreeMap;

use projekt_graph::{Command, History, Liaison, Origin, NodeId, ParamKind, ParamValue, registry};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Référence à un nœud : un identifiant existant, ou la `ref` d'un `ajouter_noeud` du même lot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum NoeudMcp {
    /// Identifiant d'un nœud existant.
    Id(u64),
    /// Nom donné par `ref` à un nœud créé plus haut dans le même lot.
    Ref(String),
}

/// Port d'un nœud.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PortMcp {
    pub noeud: NoeudMcp,
    /// Nom du port (voir `describe_capabilities`).
    pub port: String,
}

/// Une commande du lot (champ `op` : nom de l'opération).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum CommandeMcp {
    /// Ajoute un nœud. `params` règle des paramètres (valeurs JSON : nombre, booléen, texte,
    /// tableau de 2 / 3 / 4 nombres pour vec2 / vec3 / couleur).
    AjouterNoeud {
        kind: String,
        #[serde(default)]
        position: [f32; 2],
        nom: Option<String>,
        /// Nom local pour désigner ce nœud dans les commandes suivantes du lot.
        #[serde(rename = "ref")]
        ref_: Option<String>,
        #[serde(default)]
        params: BTreeMap<String, Value>,
    },
    SupprimerNoeud { noeud: NoeudMcp },
    /// Relie une sortie (`de`) à une entrée (`vers`).
    Relier { de: PortMcp, vers: PortMcp },
    Delier { de: PortMcp, vers: PortMcp },
    ReglerParametre { noeud: NoeudMcp, param: String, valeur: Value },
    /// Lie un paramètre numérique à un canal d'un nœud Canaux : `canal * echelle + decalage`.
    LierModulation {
        noeud: NoeudMcp,
        param: String,
        source: NoeudMcp,
        canal: String,
        echelle: Option<f32>,
        decalage: Option<f32>,
        plage: Option<[f32; 2]>,
    },
    DelierModulation { noeud: NoeudMcp, param: String },
    DeplacerNoeud { noeud: NoeudMcp, position: [f32; 2] },
    RenommerNoeud { noeud: NoeudMcp, nom: String },
    /// Range de gauche à droite les nœuds d'un composant (`composant` absent : la racine),
    /// ou seulement ceux de `noeuds`. Un seul lot de déplacements.
    RangerNoeuds { composant: Option<NoeudMcp>, noeuds: Option<Vec<NoeudMcp>> },
    /// Regroupe des nœuds d'un même niveau dans un nouveau composant. `ref` le désigne pour
    /// les commandes suivantes du lot ; son id est renvoyé dans `ids_crees`.
    Grouper {
        noeuds: Vec<NoeudMcp>,
        nom: Option<String>,
        #[serde(rename = "ref")]
        ref_: Option<String>,
    },
    /// Dégroupe un composant : son contenu revient à son niveau.
    Degrouper { composant: NoeudMcp },
    /// Expose le paramètre `param` du nœud `noeud` (contenu dans `composant`) sous le nom `nom`.
    ExposerParametre { composant: NoeudMcp, noeud: NoeudMcp, param: String, nom: Option<String> },
    /// Retire un paramètre exposé du composant (le paramètre interne ne change pas).
    MasquerParametre { composant: NoeudMcp, nom: String },
}

/// Nœud créé par un lot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IdCree {
    #[serde(rename = "ref", skip_serializing_if = "Option::is_none")]
    pub ref_: Option<String>,
    pub id: u64,
}

/// Résultat d'un lot appliqué.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultatLot {
    pub ids_crees: Vec<IdCree>,
    /// Révision du graphe après le lot.
    pub revision: u64,
}

/// Erreur de validation d'une commande du lot (rien n'est appliqué).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErreurCommande {
    /// Position de la commande dans le lot (à partir de 0).
    pub index: usize,
    pub message: String,
}

fn err(index: usize, message: impl Into<String>) -> ErreurCommande {
    ErreurCommande { index, message: message.into() }
}

fn resoudre(n: &NoeudMcp, refs: &BTreeMap<String, NodeId>) -> Result<NodeId, String> {
    match n {
        NoeudMcp::Id(i) => Ok(NodeId(*i)),
        NoeudMcp::Ref(r) => refs
            .get(r.trim_start_matches('$'))
            .copied()
            .or_else(|| r.parse::<u64>().ok().map(NodeId))
            .ok_or_else(|| format!("référence inconnue : {r}")),
    }
}

fn nombres<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let a = v.as_array()?;
    if a.len() != N {
        return None;
    }
    let mut out = [0.0; N];
    for (o, x) in out.iter_mut().zip(a) {
        *o = x.as_f64()? as f32;
    }
    Some(out)
}

/// Convertit une valeur JSON en valeur de paramètre, selon le genre attendu (déduit du JSON
/// quand le paramètre n'est pas connu du registre).
fn valeur(v: &Value, genre: Option<ParamKind>) -> Result<ParamValue, String> {
    let genre = genre.or(match v {
        Value::Bool(_) => Some(ParamKind::Bool),
        Value::Number(_) => Some(ParamKind::Float),
        Value::String(_) => Some(ParamKind::Texte),
        Value::Array(a) => match a.len() {
            2 => Some(ParamKind::Vec2),
            3 => Some(ParamKind::Vec3),
            4 => Some(ParamKind::Couleur),
            _ => None,
        },
        _ => None,
    });
    let faux = || format!("valeur JSON inattendue pour un paramètre {genre:?} : {v}");
    match genre.ok_or_else(faux)? {
        ParamKind::Float => v.as_f64().map(|x| ParamValue::Float(x as f32)).ok_or_else(faux),
        ParamKind::Int => v
            .as_i64()
            .or_else(|| v.as_f64().filter(|x| x.fract() == 0.0).map(|x| x as i64))
            .and_then(|x| i32::try_from(x).ok())
            .map(ParamValue::Int)
            .ok_or_else(faux),
        ParamKind::Bool => v.as_bool().map(ParamValue::Bool).ok_or_else(faux),
        ParamKind::Vec2 => nombres::<2>(v).map(ParamValue::Vec2).ok_or_else(faux),
        ParamKind::Vec3 => nombres::<3>(v).map(ParamValue::Vec3).ok_or_else(faux),
        ParamKind::Couleur => nombres::<4>(v).map(ParamValue::Couleur).ok_or_else(faux),
        ParamKind::Texte => v.as_str().map(|s| ParamValue::Texte(s.to_string())).ok_or_else(faux),
    }
}

/// Valeur d'un paramètre en JSON simple : nombre, booléen, texte, ou tableau de nombres pour
/// les vecteurs et couleurs (le même format que celui que lit `valeur`).
pub fn valeur_json(v: &ParamValue) -> Value {
    match v {
        ParamValue::Float(x) => serde_json::json!(x),
        ParamValue::Int(x) => serde_json::json!(x),
        ParamValue::Bool(b) => Value::Bool(*b),
        ParamValue::Vec2(a) => serde_json::json!(a),
        ParamValue::Vec3(a) => serde_json::json!(a),
        ParamValue::Couleur(a) => serde_json::json!(a),
        ParamValue::Texte(t) => Value::String(t.clone()),
    }
}

fn genre_param(h: &History, node: NodeId, param: &str) -> Option<ParamKind> {
    let kind = &h.graph().node(node)?.kind;
    registry().get(kind)?.parametre(param).map(|p| p.type_)
}

/// Valide le lot sur une copie de l'historique (toutes les erreurs sont rapportées), puis
/// l'applique d'un bloc : une seule entrée d'historique, annulable d'un `undo`. En cas
/// d'erreur, l'historique réel n'est pas touché.
pub fn appliquer_commandes(h: &mut History, commandes: Vec<CommandeMcp>) -> Result<ResultatLot, Vec<ErreurCommande>> {
    let mut essai = h.clone();
    let mut refs: BTreeMap<String, NodeId> = BTreeMap::new();
    let mut ids_crees = Vec::new();
    let mut lot: Vec<Command> = Vec::new();
    let mut erreurs = Vec::new();

    for (i, c) in commandes.iter().enumerate() {
        let traduit = traduire(c, &essai, &refs);
        let cmds = match traduit {
            Ok(cmds) => cmds,
            Err(m) => {
                erreurs.push(err(i, m));
                continue;
            }
        };
        // Seuls un ajout de nœud et un regroupement créent un nœud désigné par la commande :
        // `created` ne vient que de leur primitive (AddNode ou Group), jamais des réglages.
        let designe = match c {
            CommandeMcp::AjouterNoeud { ref_, .. } | CommandeMcp::Grouper { ref_, .. } => Some(ref_),
            _ => None,
        };
        for cmd in cmds {
            match essai.apply(cmd.clone()) {
                Ok(a) => {
                    lot.push(cmd);
                    if let (Some(id), Some(ref_)) = (a.created, designe) {
                        if let Some(r) = ref_ {
                            refs.insert(r.trim_start_matches('$').to_string(), id);
                        }
                        ids_crees.push(IdCree { ref_: ref_.clone(), id: id.0 });
                    }
                }
                Err(e) => {
                    erreurs.push(err(i, e.to_string()));
                    break;
                }
            }
        }
    }
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    if !lot.is_empty() {
        // Un lot du MCP est toujours d'origine MCP, que l'hôte l'enveloppe ou non dans
        // `with_origin` : c'est ce qui permet à `undo` (MCP) de refuser un geste de l'utilisateur.
        h.with_origin(Origin::Mcp, |h| h.apply_batch(lot)).map_err(|e| vec![err(0, e.to_string())])?;
    }
    Ok(ResultatLot { ids_crees, revision: h.graph().revision() })
}

fn traduire(c: &CommandeMcp, h: &History, refs: &BTreeMap<String, NodeId>) -> Result<Vec<Command>, String> {
    let n = |x: &NoeudMcp| resoudre(x, refs);
    let port = |p: &PortMcp| Ok::<_, String>((resoudre(&p.noeud, refs)?, p.port.clone()));
    Ok(match c {
        CommandeMcp::AjouterNoeud { kind, position, nom, params, .. } => {
            let def = registry().get(kind).ok_or_else(|| format!("type de nœud inconnu : {kind}"))?;
            let mut cmds = vec![Command::AddNode { kind: kind.clone(), position: *position, nom: nom.clone() }];
            let futur = h.graph().next_node_id();
            for (p, v) in params {
                let genre = def.parametre(p).map(|d| d.type_);
                cmds.push(Command::SetParam { node: futur, param: p.clone(), value: valeur(v, genre)? });
            }
            cmds
        }
        CommandeMcp::SupprimerNoeud { noeud } => vec![Command::RemoveNode { node: n(noeud)? }],
        CommandeMcp::Relier { de, vers } => vec![Command::Connect { from: port(de)?, to: port(vers)? }],
        CommandeMcp::Delier { de, vers } => vec![Command::Disconnect { from: port(de)?, to: port(vers)? }],
        CommandeMcp::ReglerParametre { noeud, param, valeur: v } => {
            let node = n(noeud)?;
            let value = valeur(v, genre_param(h, node, param))?;
            vec![Command::SetParam { node, param: param.clone(), value }]
        }
        CommandeMcp::LierModulation { noeud, param, source, canal, echelle, decalage, plage } => {
            let mut liaison = Liaison::new(n(source)?, canal);
            liaison.echelle = echelle.unwrap_or(1.0);
            liaison.decalage = decalage.unwrap_or(0.0);
            liaison.plage = *plage;
            vec![Command::BindParam { node: n(noeud)?, param: param.clone(), liaison }]
        }
        CommandeMcp::DelierModulation { noeud, param } => {
            vec![Command::UnbindParam { node: n(noeud)?, param: param.clone() }]
        }
        CommandeMcp::DeplacerNoeud { noeud, position } => vec![Command::MoveNode { node: n(noeud)?, position: *position }],
        CommandeMcp::RenommerNoeud { noeud, nom } => vec![Command::RenameNode { node: n(noeud)?, nom: nom.clone() }],
        CommandeMcp::Grouper { noeuds, nom, .. } => {
            let nodes = noeuds.iter().map(n).collect::<Result<Vec<NodeId>, String>>()?;
            vec![Command::Group { nodes, nom: nom.clone() }]
        }
        CommandeMcp::Degrouper { composant } => vec![Command::Ungroup { composant: n(composant)? }],
        CommandeMcp::ExposerParametre { composant, noeud, param, nom } => vec![Command::ExposeParam {
            composant: n(composant)?,
            node: n(noeud)?,
            param: param.clone(),
            nom: nom.clone(),
        }],
        CommandeMcp::MasquerParametre { composant, nom } => {
            vec![Command::HideParam { composant: n(composant)?, nom: nom.clone() }]
        }
        CommandeMcp::RangerNoeuds { composant, noeuds } => {
            let niveau = composant.as_ref().map(n).transpose()?;
            if let Some(c) = niveau
                && !h.graph().est_composant(c)
            {
                return Err(format!("le nœud {} n'est pas un composant", c.0));
            }
            let choisis = noeuds.as_ref().map(|v| v.iter().map(n).collect::<Result<Vec<NodeId>, String>>()).transpose()?;
            match projekt_graph::rangement::ranger(h.graph(), niveau, choisis.as_deref()) {
                Command::Batch(v) => v,
                autre => vec![autre],
            }
        }
    })
}
