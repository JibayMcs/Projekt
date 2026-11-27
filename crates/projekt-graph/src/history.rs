//! Historique d'annulation : undo, redo, gestes continus regroupés, lots atomiques.

use crate::{Applied, Command, Graph, GraphError, NodeId};

#[derive(Debug, Clone, PartialEq)]
enum GestureKey {
    Param(NodeId, String),
    Move(NodeId),
    Liaison(NodeId, String),
    Custom(String),
}

/// Clé de regroupement automatique des gestes continus (dans un groupe ouvert).
fn auto_key(cmd: &Command) -> Option<GestureKey> {
    match cmd {
        Command::SetParam { node, param, .. } => Some(GestureKey::Param(*node, param.clone())),
        Command::MoveNode { node, .. } => Some(GestureKey::Move(*node)),
        Command::BindParam { node, param, .. } => Some(GestureKey::Liaison(*node, param.clone())),
        _ => None,
    }
}

/// Auteur d'une entrée d'historique : l'utilisateur (geste à l'écran, raccourcis) ou un agent
/// passant par le serveur MCP. Sert à refuser qu'un agent annule un geste de l'utilisateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Origin {
    #[default]
    User,
    Mcp,
}

impl Origin {
    /// Origine d'une entrée formée de plusieurs modifications : le MCP l'emporte, pour que
    /// l'annulation par un agent reste refusée tant qu'un geste de l'utilisateur y est mêlé.
    fn fusion(self, autre: Origin) -> Origin {
        if self == Origin::Mcp || autre == Origin::Mcp { Origin::Mcp } else { Origin::User }
    }
}

#[derive(Debug, Clone)]
struct Entry {
    forward: Command,
    inverse: Command,
    key: Option<GestureKey>,
    origin: Origin,
}

/// Possède le graphe : toute modification passe par ici pour être annulable.
#[derive(Debug, Clone)]
pub struct History {
    graph: Graph,
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    group: Option<Vec<Entry>>,
    /// Vrai juste après une commande à clé explicite : la suivante peut fusionner.
    merge_open: bool,
    /// Origine des commandes appliquées maintenant (voir [`History::with_origin`]).
    origin: Origin,
}

impl History {
    pub fn new(graph: Graph) -> Self {
        Self { graph, undo: vec![], redo: vec![], group: None, merge_open: false, origin: Origin::User }
    }

    /// Exécute `f` avec `origin` pour origine des commandes appliquées, puis rétablit l'origine
    /// précédente. Une modification faite hors de cet appel est de l'utilisateur.
    pub fn with_origin<R>(&mut self, origin: Origin, f: impl FnOnce(&mut History) -> R) -> R {
        let precedente = std::mem::replace(&mut self.origin, origin);
        let resultat = f(self);
        self.origin = precedente;
        resultat
    }

    /// Origine de l'entrée que `undo` annulerait (groupe ouvert compris), `None` si rien.
    pub fn origin_of_undo(&self) -> Option<Origin> {
        if let Some(g) = self.group.as_ref().filter(|g| !g.is_empty()) {
            return g.iter().map(|e| e.origin).reduce(Origin::fusion);
        }
        self.undo.last().map(|e| e.origin)
    }

    /// Origine de l'entrée que `redo` rétablirait, `None` si rien.
    pub fn origin_of_redo(&self) -> Option<Origin> {
        self.redo.last().map(|e| e.origin)
    }

    pub fn graph(&self) -> &Graph {
        &self.graph
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() || self.group.as_ref().is_some_and(|g| !g.is_empty())
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Applique une commande et l'enregistre. Dans un groupe ouvert, les commandes
    /// successives `SetParam`/`MoveNode` sur le même nœud (et paramètre) fusionnent.
    pub fn apply(&mut self, cmd: Command) -> Result<Applied, GraphError> {
        self.enregistre(cmd, None)
    }

    /// Comme `apply`, avec une clé de regroupement : les commandes successives de
    /// même clé forment une seule entrée d'historique (jusqu'à toute autre action).
    pub fn apply_with_key(&mut self, cmd: Command, key: &str) -> Result<Applied, GraphError> {
        self.enregistre(cmd, Some(GestureKey::Custom(key.to_string())))
    }

    /// Lot atomique en une seule entrée d'historique (usage du MCP).
    pub fn apply_batch(&mut self, cmds: Vec<Command>) -> Result<Applied, GraphError> {
        self.apply(Command::Batch(cmds))
    }

    /// Ouvre une transaction : tout ce qui suit jusqu'à `end_group` sera annulé d'un coup.
    pub fn begin_group(&mut self) {
        if self.group.is_none() {
            self.merge_open = false;
            self.group = Some(vec![]);
        }
    }

    /// Ferme la transaction et la range en une entrée d'historique.
    pub fn end_group(&mut self) {
        let Some(mut g) = self.group.take() else { return };
        self.merge_open = false;
        match g.len() {
            0 => {}
            1 => {
                let mut e = g.remove(0);
                e.key = None;
                self.undo.push(e);
            }
            _ => {
                let forward = Command::Batch(g.iter().map(|e| e.forward.clone()).collect());
                let inverse = Command::Batch(g.iter().rev().map(|e| e.inverse.clone()).collect());
                let origin = g.iter().map(|e| e.origin).reduce(Origin::fusion).unwrap_or_default();
                self.undo.push(Entry { forward, inverse, key: None, origin });
            }
        }
    }

    pub fn undo(&mut self) -> Result<Option<Applied>, GraphError> {
        self.end_group();
        // La fusion ne vaut qu'avec la commande précédente : après un undo, plus de fusion.
        self.merge_open = false;
        let Some(e) = self.undo.pop() else { return Ok(None) };
        match self.graph.apply(e.inverse.clone()) {
            Ok(a) => {
                self.redo.push(e);
                Ok(Some(a))
            }
            Err(err) => {
                self.undo.push(e);
                Err(err)
            }
        }
    }

    pub fn redo(&mut self) -> Result<Option<Applied>, GraphError> {
        self.end_group();
        self.merge_open = false;
        let Some(e) = self.redo.pop() else { return Ok(None) };
        match self.graph.apply(e.forward.clone()) {
            Ok(a) => {
                self.undo.push(Entry { key: None, ..e });
                Ok(Some(a))
            }
            Err(err) => {
                self.redo.push(e);
                Err(err)
            }
        }
    }

    fn enregistre(&mut self, cmd: Command, explicite: Option<GestureKey>) -> Result<Applied, GraphError> {
        // Lot vide (rien à ranger, rien à coller) : aucune entrée d'annulation, et le refaire reste.
        let vide = matches!(&cmd, Command::Batch(v) if v.is_empty());
        let a = self.graph.apply(cmd)?;
        if vide {
            return Ok(a);
        }
        self.redo.clear();
        let key = explicite.or_else(|| if self.group.is_some() { auto_key(&a.forward) } else { None });
        let origine = self.origin;
        let entry = Entry { forward: a.forward.clone(), inverse: a.inverse.clone(), key: key.clone(), origin: origine };
        if let Some(g) = &mut self.group {
            match g.last_mut() {
                Some(d) if key.is_some() && d.key == key => {
                    d.forward = entry.forward;
                    d.origin = d.origin.fusion(origine);
                }
                _ => g.push(entry),
            }
        } else {
            match self.undo.last_mut() {
                Some(d) if self.merge_open && key.is_some() && d.key == key => {
                    d.forward = entry.forward;
                    d.origin = d.origin.fusion(origine);
                }
                _ => self.undo.push(entry),
            }
            self.merge_open = key.is_some();
        }
        Ok(a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ajouter(h: &mut History) {
        h.apply(Command::AddNode { kind: "texture.couleur".into(), position: [0.0, 0.0], nom: None }).unwrap();
    }

    #[test]
    fn un_lot_vide_ne_cree_aucune_entree_d_annulation() {
        let mut h = History::new(Graph::default());
        h.apply_batch(vec![]).unwrap();
        assert!(!h.can_undo(), "un lot vide n'a rien à annuler");
        h.begin_group();
        h.apply_batch(vec![]).unwrap();
        h.end_group();
        assert!(!h.can_undo(), "un groupe ne contenant qu'un lot vide ne crée pas d'entrée");
    }

    #[test]
    fn un_lot_vide_garde_le_refaire_et_ne_touche_pas_l_annulation_precedente() {
        let mut h = History::new(Graph::default());
        ajouter(&mut h);
        h.undo().unwrap();
        assert!(h.can_redo());
        h.apply_batch(vec![]).unwrap();
        assert!(h.can_redo(), "un lot vide ne vide pas le refaire");
        assert!(!h.can_undo());
        ajouter(&mut h);
        h.undo().unwrap();
        assert!(!h.can_undo(), "l'annulation précédente n'est pas touchée par le lot vide");
    }
}
