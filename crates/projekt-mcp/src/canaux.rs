//! Lecture des canaux des nœuds Canaux (audio.analysis, value.lfo...) pour régler des seuils.

use projekt_graph::{Graph, NodeId, PortType, registry};
use serde::{Deserialize, Serialize};

/// Un canal nommé et sa valeur courante.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanalValeur {
    pub nom: String,
    pub valeur: f32,
}

/// Un nœud Canaux et ses canaux courants.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoeudCanaux {
    pub id: u64,
    pub nom: String,
    pub kind: String,
    pub canaux: Vec<CanalValeur>,
}

/// Vrai si le type de nœud produit une sortie Canaux.
pub fn produit_des_canaux(kind: &str) -> bool {
    registry().get(kind).is_some_and(|d| d.outputs.iter().any(|p| p.type_ == PortType::Channels))
}

/// Canaux des nœuds demandés (ou de tous les nœuds Canaux du graphe), lus par `valeurs`.
/// Un identifiant absent du graphe, ou d'un nœud qui ne produit pas de canaux, est une erreur.
pub fn rapport_canaux(
    graphe: &Graph,
    noeuds: Option<&[NodeId]>,
    valeurs: impl Fn(NodeId) -> Vec<(String, f32)>,
) -> Result<Vec<NoeudCanaux>, String> {
    let cibles: Vec<NodeId> = match noeuds {
        Some(ids) => {
            for &id in ids {
                let Some(n) = graphe.node(id) else { return Err(format!("nœud {} introuvable", id.0)) };
                if !produit_des_canaux(&n.kind) {
                    return Err(format!("le nœud {} ({}) ne produit pas de canaux", id.0, n.kind));
                }
            }
            ids.to_vec()
        }
        None => graphe.nodes().filter(|n| produit_des_canaux(&n.kind)).map(|n| n.id).collect(),
    };
    Ok(cibles
        .into_iter()
        .filter_map(|id| graphe.node(id).map(|n| (id, n)))
        .map(|(id, n)| NoeudCanaux {
            id: id.0,
            nom: n.name.clone(),
            kind: n.kind.clone(),
            canaux: valeurs(id).into_iter().map(|(nom, valeur)| CanalValeur { nom, valeur }).collect(),
        })
        .collect())
}
