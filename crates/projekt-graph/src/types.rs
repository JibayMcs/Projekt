//! Types de ports et valeurs de paramètres.

use serde::{Deserialize, Serialize};

use crate::GraphError;

/// Type de donnée circulant sur un lien.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PortType {
    Texture,
    Canaux,
    Geometrie,
    Valeur,
}

/// Valeur d'un paramètre de nœud.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ParamValue {
    Float(f32),
    Int(i32),
    Bool(bool),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Couleur([f32; 4]),
    Texte(String),
}

/// Genre d'une valeur de paramètre (sans la valeur).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParamKind {
    Float,
    Int,
    Bool,
    Vec2,
    Vec3,
    Couleur,
    Texte,
}

impl ParamValue {
    pub fn kind(&self) -> ParamKind {
        match self {
            Self::Float(_) => ParamKind::Float,
            Self::Int(_) => ParamKind::Int,
            Self::Bool(_) => ParamKind::Bool,
            Self::Vec2(_) => ParamKind::Vec2,
            Self::Vec3(_) => ParamKind::Vec3,
            Self::Couleur(_) => ParamKind::Couleur,
            Self::Texte(_) => ParamKind::Texte,
        }
    }

    /// Composantes numériques, pour la vérification de plage.
    fn composantes(&self) -> Vec<f32> {
        match self {
            Self::Float(v) => vec![*v],
            Self::Int(v) => vec![*v as f32],
            Self::Vec2(v) => v.to_vec(),
            Self::Vec3(v) => v.to_vec(),
            Self::Couleur(v) => v.to_vec(),
            Self::Bool(_) | Self::Texte(_) => vec![],
        }
    }
}

/// Description d'un paramètre d'un type de nœud.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParamDef {
    pub id: String,
    /// Libellé affiché (français).
    pub libelle: String,
    #[serde(rename = "type")]
    pub type_: ParamKind,
    pub defaut: ParamValue,
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub unite: Option<String>,
    /// Libellés des valeurs d'un paramètre `Int` à choix (valeur 0, 1, 2...) : l'interface
    /// affiche alors une liste déroulante.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choix: Vec<String>,
}

impl ParamDef {
    pub fn new(id: &str, libelle: &str, defaut: ParamValue) -> Self {
        Self {
            id: id.into(),
            libelle: libelle.into(),
            type_: defaut.kind(),
            defaut,
            min: None,
            max: None,
            unite: None,
            choix: vec![],
        }
    }

    /// Paramètre `Int` à choix : valeur entre 0 et `libelles.len() - 1`, plage comprise.
    pub fn choix(mut self, libelles: &[&str]) -> Self {
        self.choix = libelles.iter().map(|l| l.to_string()).collect();
        self.min = Some(0.0);
        self.max = Some(libelles.len().saturating_sub(1) as f32);
        self
    }

    pub fn plage(mut self, min: f32, max: f32) -> Self {
        self.min = Some(min);
        self.max = Some(max);
        self
    }

    pub fn unite(mut self, unite: &str) -> Self {
        self.unite = Some(unite.into());
        self
    }

    /// Vérifie le type, la finitude et la plage d'une valeur.
    pub fn valider(&self, valeur: &ParamValue) -> Result<(), GraphError> {
        if valeur.kind() != self.type_ {
            return Err(GraphError::MauvaisTypeValeur(self.id.clone()));
        }
        for c in valeur.composantes() {
            if !c.is_finite() {
                return Err(GraphError::NonFinie);
            }
            if self.min.is_some_and(|m| c < m) || self.max.is_some_and(|m| c > m) {
                return Err(GraphError::HorsPlage(self.id.clone()));
            }
        }
        Ok(())
    }
}
