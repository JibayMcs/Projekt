//! Port types and parameter values.

use serde::{Deserialize, Serialize};

use crate::GraphError;

/// Type of data flowing over a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PortType {
    Texture,
    Channels,
    Geometry,
    Value,
}

/// Value of a node parameter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ParamValue {
    Float(f32),
    Int(i32),
    Bool(bool),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Color([f32; 4]),
    Text(String),
}

/// Kind of a parameter value (without the value itself).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParamKind {
    Float,
    Int,
    Bool,
    Vec2,
    Vec3,
    Color,
    Text,
}

impl ParamValue {
    pub fn kind(&self) -> ParamKind {
        match self {
            Self::Float(_) => ParamKind::Float,
            Self::Int(_) => ParamKind::Int,
            Self::Bool(_) => ParamKind::Bool,
            Self::Vec2(_) => ParamKind::Vec2,
            Self::Vec3(_) => ParamKind::Vec3,
            Self::Color(_) => ParamKind::Color,
            Self::Text(_) => ParamKind::Text,
        }
    }

    /// Numeric components, for the range check.
    fn components(&self) -> Vec<f32> {
        match self {
            Self::Float(v) => vec![*v],
            Self::Int(v) => vec![*v as f32],
            Self::Vec2(v) => v.to_vec(),
            Self::Vec3(v) => v.to_vec(),
            Self::Color(v) => v.to_vec(),
            Self::Bool(_) | Self::Text(_) => vec![],
        }
    }
}

/// Description of a parameter of a node kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParamDef {
    pub id: String,
    /// Displayed label (French).
    pub label: String,
    #[serde(rename = "type")]
    pub type_: ParamKind,
    pub default: ParamValue,
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub unit: Option<String>,
    /// Labels of the values of a choice `Int` parameter (value 0, 1, 2...): the UI then
    /// shows a drop-down list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
}

impl ParamDef {
    pub fn new(id: &str, label: &str, default: ParamValue) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            type_: default.kind(),
            default,
            min: None,
            max: None,
            unit: None,
            choices: vec![],
        }
    }

    /// Choice `Int` parameter: value between 0 and `labels.len() - 1`, inclusive.
    pub fn choices(mut self, labels: &[&str]) -> Self {
        self.choices = labels.iter().map(|l| l.to_string()).collect();
        self.min = Some(0.0);
        self.max = Some(labels.len().saturating_sub(1) as f32);
        self
    }

    pub fn range(mut self, min: f32, max: f32) -> Self {
        self.min = Some(min);
        self.max = Some(max);
        self
    }

    pub fn unit(mut self, unit: &str) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// Checks the type, the finiteness and the range of a value.
    pub fn validate(&self, value: &ParamValue) -> Result<(), GraphError> {
        if value.kind() != self.type_ {
            return Err(GraphError::WrongValueType(self.id.clone()));
        }
        for c in value.components() {
            if !c.is_finite() {
                return Err(GraphError::NotFinite);
            }
            if self.min.is_some_and(|m| c < m) || self.max.is_some_and(|m| c > m) {
                return Err(GraphError::OutOfRange(self.id.clone()));
            }
        }
        Ok(())
    }
}
