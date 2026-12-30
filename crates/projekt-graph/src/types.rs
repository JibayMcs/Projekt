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
    /// List of 2D points in normalized image coordinates (origin at the top left, like uv).
    Points(Vec<[f32; 2]>),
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
    Points,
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
            Self::Points(_) => ParamKind::Points,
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
            Self::Points(v) => {
                v.len().hash(state);
                for p in v {
                    floats(p, state);
                }
            }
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
            Self::Points(v) => v.iter().flatten().copied().collect(),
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
    /// For a `Points` parameter: maximum number of points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_points: Option<usize>,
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
    /// `Text` parameter edited on several lines.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub multiline: bool,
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
            max_points: None,
            choices: vec![],
            path: None,
            hidden: false,
            multiline: false,
        }
    }

    /// Keeps the parameter out of the parameters panel (still saved, validated and writable).
    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    /// `Text` parameter edited on several lines.
    pub fn multiline(mut self) -> Self {
        self.multiline = true;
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

    /// Maximum number of points of a `Points` parameter.
    pub fn max_points(mut self, n: usize) -> Self {
        self.max_points = Some(n);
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
        if let (ParamValue::Points(p), Some(max)) = (value, self.max_points)
            && p.len() > max
        {
            return Err(GraphError::TooManyPoints(self.id.clone()));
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

/// Regular grid of `cols` x `rows` points spanning the unit square, row by row (row 0 at the
/// top), with `x = i / (cols - 1)` and `y = j / (rows - 1)`. A single column or row sits at 0.5.
pub fn regular_grid(cols: usize, rows: usize) -> Vec<[f32; 2]> {
    let at = |i: usize, n: usize| if n <= 1 { 0.5 } else { i as f32 / (n - 1) as f32 };
    (0..rows).flat_map(|j| (0..cols).map(move |i| [at(i, cols), at(j, rows)])).collect()
}

/// Resamples a grid of points (row by row, `old_cols` x `old_rows`) to `new_cols` x `new_rows`
/// by bilinear interpolation, so the deformed surface keeps its shape. A grid whose size does
/// not match `points.len()` (or an empty one) gives a regular grid.
pub fn resample_grid(points: &[[f32; 2]], old_cols: usize, old_rows: usize, new_cols: usize, new_rows: usize) -> Vec<[f32; 2]> {
    if old_cols == 0 || old_rows == 0 || points.len() != old_cols * old_rows {
        return regular_grid(new_cols, new_rows);
    }
    let at = |i: usize, j: usize| points[j * old_cols + i];
    // Position of a new index in the old grid, as (lower index, fraction).
    let src = |i: usize, new_n: usize, old_n: usize| {
        if new_n <= 1 || old_n <= 1 {
            return (0, 0.0);
        }
        let t = i as f32 / (new_n - 1) as f32 * (old_n - 1) as f32;
        let lo = (t.floor() as usize).min(old_n - 2);
        (lo, t - lo as f32)
    };
    let mut out = Vec::with_capacity(new_cols * new_rows);
    for j in 0..new_rows {
        let (j0, fy) = src(j, new_rows, old_rows);
        let j1 = (j0 + 1).min(old_rows - 1);
        for i in 0..new_cols {
            let (i0, fx) = src(i, new_cols, old_cols);
            let i1 = (i0 + 1).min(old_cols - 1);
            let mix = |a: [f32; 2], b: [f32; 2], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let top = mix(at(i0, j0), at(i1, j0), fx);
            let bottom = mix(at(i0, j1), at(i1, j1), fx);
            out.push(mix(top, bottom, fy));
        }
    }
    out
}

#[cfg(test)]
mod points_tests {
    use super::*;

    #[test]
    fn regular_grid_spans_the_unit_square() {
        let g = regular_grid(3, 2);
        assert_eq!(g, vec![[0.0, 0.0], [0.5, 0.0], [1.0, 0.0], [0.0, 1.0], [0.5, 1.0], [1.0, 1.0]]);
        assert_eq!(regular_grid(1, 1), vec![[0.5, 0.5]]);
        assert!(regular_grid(0, 3).is_empty());
    }

    #[test]
    fn resample_keeps_a_regular_grid_regular() {
        let g = resample_grid(&regular_grid(2, 2), 2, 2, 5, 3);
        assert_eq!(g.len(), 15);
        for (a, b) in g.iter().zip(regular_grid(5, 3)) {
            assert!((a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6);
        }
    }

    #[test]
    fn resample_follows_a_moved_point() {
        let mut g = regular_grid(3, 3);
        g[4] = [0.7, 0.3];
        let same = resample_grid(&g, 3, 3, 3, 3);
        assert_eq!(same, g);
        // The middle of a 5x5 grid is still the moved point; the corners do not move.
        let finer = resample_grid(&g, 3, 3, 5, 5);
        assert_eq!(finer[12], [0.7, 0.3]);
        assert_eq!(finer[0], [0.0, 0.0]);
        assert_eq!(finer[24], [1.0, 1.0]);
    }

    #[test]
    fn resample_of_an_inconsistent_grid_is_regular() {
        assert_eq!(resample_grid(&[[0.0, 0.0]], 2, 2, 2, 2), regular_grid(2, 2));
        assert_eq!(resample_grid(&[], 0, 0, 2, 1), regular_grid(2, 1));
    }

    #[test]
    fn validate_points() {
        let def = ParamDef::new("p", ParamValue::Points(vec![])).range(0.0, 1.0).max_points(2);
        assert!(def.validate(&ParamValue::Points(vec![[0.0, 1.0], [0.5, 0.5]])).is_ok());
        assert!(matches!(def.validate(&ParamValue::Points(vec![[0.0; 2]; 3])), Err(GraphError::TooManyPoints(_))));
        assert!(matches!(def.validate(&ParamValue::Points(vec![[f32::NAN, 0.0]])), Err(GraphError::NotFinite)));
        assert!(matches!(def.validate(&ParamValue::Points(vec![[0.0, 2.0]])), Err(GraphError::OutOfRange(_))));
    }

    #[test]
    fn points_round_trip_through_json() {
        let v = ParamValue::Points(vec![[0.0, 0.25], [1.0, 0.5]]);
        let json = serde_json::to_string(&v).unwrap();
        assert_eq!(json, r#"{"Points":[[0.0,0.25],[1.0,0.5]]}"#);
        assert_eq!(serde_json::from_str::<ParamValue>(&json).unwrap(), v);
    }
}
