//! Port types and parameter values.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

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

    /// Feeds the value to `state`, without allocating: floats by their bits (`0.0` and `-0.0`
    /// differ, every NaN is the same). Not the `Hash` trait: its contract does not hold with
    /// the float equality of `PartialEq`.
    pub fn hash_bits<H: Hasher>(&self, state: &mut H) {
        fn floats<H: Hasher>(values: &[f32], state: &mut H) {
            for v in values {
                if v.is_nan() { f32::NAN } else { *v }.to_bits().hash(state);
            }
        }
        std::mem::discriminant(self).hash(state);
        match self {
            Self::Float(v) => floats(std::slice::from_ref(v), state),
            Self::Int(v) => v.hash(state),
            Self::Bool(v) => v.hash(state),
            Self::Vec2(v) => floats(v, state),
            Self::Vec3(v) => floats(v, state),
            Self::Color(v) => floats(v, state),
            Self::Text(v) => v.hash(state),
        }
    }

    /// True if every numeric component is finite (always true for `Bool` and `Text`).
    pub fn is_finite(&self) -> bool {
        self.components().iter().all(|c| c.is_finite())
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

/// Feeds a map of parameter values to `state` (see [`ParamValue::hash_bits`]).
pub fn hash_param_map<H: Hasher>(params: &BTreeMap<String, ParamValue>, state: &mut H) {
    params.len().hash(state);
    for (id, value) in params {
        id.hash(state);
        value.hash_bits(state);
    }
}

/// Hash of the content of a map of parameter values: equal maps give equal hashes, within one
/// run of the program (it is not meant to be saved).
pub fn hash_params(params: &BTreeMap<String, ParamValue>) -> u64 {
    let mut h = DefaultHasher::new();
    hash_param_map(params, &mut h);
    h.finish()
}

/// Nature of a `Text` parameter that designates something on disk: the interface offers to
/// browse for it and accepts it by drag and drop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PathKind {
    /// A file with one of these extensions (lowercase, without the dot).
    File { extensions: Vec<String> },
    /// A folder.
    Folder,
}

impl PathKind {
    /// True if `path` can be the value of the parameter: a file by its extension
    /// (case-insensitive), a folder when `is_folder` says so.
    pub fn accepts(&self, path: &std::path::Path, is_folder: bool) -> bool {
        match self {
            Self::File { extensions } => {
                !is_folder
                    && path.extension().is_some_and(|e| extensions.iter().any(|x| e.eq_ignore_ascii_case(x)))
            }
            Self::Folder => is_folder,
        }
    }
}

/// Description of a parameter of a node kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParamDef {
    pub id: String,
    /// Displayed label, looked up in the catalog when the parameter is attached to a node
    /// kind (see [`ParamDef::localized`]).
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
    /// Set when the value of a `Text` parameter is a file or folder path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathKind>,
    /// Set for a value edited by a dedicated tool: the parameters panel does not show it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

impl ParamDef {
    /// Parameter without a label: the label and the choices come from the catalog, with the
    /// keys of [`ParamDef::localized`], when the parameter is added to a node kind.
    pub fn new(id: &str, default: ParamValue) -> Self {
        Self {
            id: id.into(),
            label: String::new(),
            type_: default.kind(),
            default,
            min: None,
            max: None,
            unit: None,
            choices: vec![],
            path: None,
            hidden: false,
        }
    }

    /// Keeps the parameter out of the parameters panel (still saved, validated and writable).
    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    /// `Text` parameter holding the path of a file with one of these extensions.
    pub fn file(mut self, extensions: &[&str]) -> Self {
        self.path = Some(PathKind::File { extensions: extensions.iter().map(|e| (*e).to_string()).collect() });
        self
    }

    /// `Text` parameter holding the path of a folder.
    pub fn folder(mut self) -> Self {
        self.path = Some(PathKind::Folder);
        self
    }

    /// Choice `Int` parameter with `count` values, from 0 to `count - 1`: the labels of the
    /// values come from the catalog (see [`ParamDef::localized`]).
    pub fn choices(mut self, count: usize) -> Self {
        self.choices = vec![String::new(); count];
        self.min = Some(0.0);
        self.max = Some(count.saturating_sub(1) as f32);
        self
    }

    /// Fills the label and the choice labels from the catalog. For the parameter `id` of the
    /// node kind `kind`, the keys are `node.<kind>.param.<id>.label` and
    /// `node.<kind>.param.<id>.choice.<n>`; when a node has no specific text, the shared keys
    /// `param.<id>.label` and `param.<id>.choice.<n>` apply. `None` as kind: shared keys only.
    pub fn localized(mut self, kind: Option<&str>) -> Self {
        use projekt_i18n::{has, translate};
        let pick = |tail: &str| {
            let specific = kind.map(|k| format!("node.{k}.param.{}.{tail}", self.id));
            let shared = format!("param.{}.{tail}", self.id);
            match specific {
                Some(s) if has(&s) || !has(&shared) => s,
                _ => shared,
            }
        };
        if self.label.is_empty() {
            self.label = translate(&pick("label"), &[]);
        }
        for i in 0..self.choices.len() {
            if self.choices[i].is_empty() {
                self.choices[i] = translate(&pick(&format!("choice.{i}")), &[]);
            }
        }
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

/// Key of the binding of one component of a colour parameter: `c1.r`, `c1.g`, `c1.b` or `c1.a`
/// (index 0 to 3). A binding on the whole colour keeps the plain parameter key (`c1`).
pub fn color_component_key(param: &str, index: usize) -> String {
    const NAMES: [char; 4] = ['r', 'g', 'b', 'a'];
    format!("{param}.{}", NAMES[index.min(3)])
}

/// Splits the key of a binding into the parameter and, for a colour component, its index
/// (`"c1.g"` gives `("c1", Some(1))`, `"c1"` gives `("c1", None)`).
pub fn split_binding_key(key: &str) -> (&str, Option<usize>) {
    match key.rsplit_once('.') {
        Some((param, "r")) => (param, Some(0)),
        Some((param, "g")) => (param, Some(1)),
        Some((param, "b")) => (param, Some(2)),
        Some((param, "a")) => (param, Some(3)),
        _ => (key, None),
    }
}
