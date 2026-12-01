//! Resolution and format of textures, per node.
//!
//! Every node that produces a texture carries four common parameters, added by the
//! registry (see [`common_params`]):
//! - `tex_resolution`: [`ResolutionMode`] (inherited by default, project or fixed);
//! - `tex_width`, `tex_height`: the size when it is fixed;
//! - `tex_format`: [`TextureFormat`] (`Rgba16Float` by default, or `Rgba8`).
//!
//! "Inherited" takes the resolution of the first linked Texture input (in the order of
//! the inputs of the definition); with no linked input, it is the project resolution. The
//! format is not inherited: it is the one the node sets.

use serde::{Deserialize, Serialize};

use crate::types::{ParamDef, ParamValue};
use crate::{Graph, NodeId, PortType, registry};

pub const PARAM_RESOLUTION: &str = "tex_resolution";
pub const PARAM_WIDTH: &str = "tex_width";
pub const PARAM_HEIGHT: &str = "tex_height";
pub const PARAM_FORMAT: &str = "tex_format";

/// Prefix reserved for the common parameters: a node must not use it for its own.
pub const COMMON_PREFIX: &str = "tex_";

/// Maximum side of a texture (project or node).
pub const SIDE_MAX: u32 = 8192;

/// Resolution of a new project.
pub const DEFAULT_PROJECT_RESOLUTION: [u32; 2] = [1920, 1080];

/// Resolution of projects saved before the project resolution became adjustable
/// (file without a `resolution` field): it was the fixed resolution of the engine, and it
/// is kept so that these projects render identically.
pub const LEGACY_RESOLUTION: [u32; 2] = [1280, 720];

/// Where a node gets the resolution of its texture from (value of the `tex_resolution` parameter).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResolutionMode {
    /// The one of the first linked Texture input, otherwise the project one.
    Inherited = 0,
    /// The project one.
    Project = 1,
    /// `tex_width` x `tex_height`.
    Fixed = 2,
}

impl ResolutionMode {
    pub fn from_int(v: i32) -> Self {
        match v {
            1 => Self::Project,
            2 => Self::Fixed,
            _ => Self::Inherited,
        }
    }
}

/// Format of the texture of a node (value of the `tex_format` parameter).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TextureFormat {
    /// 16-bit float per component, linear (default).
    #[default]
    Rgba16Float = 0,
    /// 8 bits per component, normalized, linear.
    Rgba8 = 1,
}

impl TextureFormat {
    pub fn from_int(v: i32) -> Self {
        match v {
            1 => Self::Rgba8,
            _ => Self::Rgba16Float,
        }
    }
}

/// Resolution and format of the output texture of a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextureOutput {
    pub width: u32,
    pub height: u32,
    pub format: TextureFormat,
}

/// The parameters common to all Texture nodes, with their default values.
pub fn common_params() -> Vec<ParamDef> {
    let side = |id: &str, label: &str, v: u32| {
        ParamDef::new(id, label, ParamValue::Int(v as i32)).range(1.0, SIDE_MAX as f32).unit("px")
    };
    vec![
        ParamDef::new(PARAM_RESOLUTION, "Résolution", ParamValue::Int(ResolutionMode::Inherited as i32))
            .choices(&["Héritée de l'entrée", "Projet", "Fixée"]),
        side(PARAM_WIDTH, "Largeur", DEFAULT_PROJECT_RESOLUTION[0]),
        side(PARAM_HEIGHT, "Hauteur", DEFAULT_PROJECT_RESOLUTION[1]),
        ParamDef::new(PARAM_FORMAT, "Format", ParamValue::Int(TextureFormat::Rgba16Float as i32))
            .choices(&["RGBA 16 bits flottant", "RGBA 8 bits"]),
    ]
}

pub(crate) fn is_valid_resolution(r: [u32; 2]) -> bool {
    r.iter().all(|c| (1..=SIDE_MAX).contains(c))
}

impl Graph {
    /// Integer parameter of a node, or its default value.
    fn int_param(&self, id: NodeId, param: &str) -> Option<i32> {
        let n = self.node(id)?;
        let v = match n.params.get(param) {
            Some(v) => v.clone(),
            None => registry().get(&n.kind)?.param(param)?.default.clone(),
        };
        match v {
            ParamValue::Int(i) => Some(i),
            _ => None,
        }
    }

    /// Node linked to the first Texture input of `id` (order of the inputs of the definition).
    pub fn first_texture_input(&self, id: NodeId) -> Option<NodeId> {
        let def = registry().get(&self.node(id)?.kind)?;
        def.inputs.iter().filter(|p| p.type_ == PortType::Texture).find_map(|p| {
            self.effective_source(&crate::PortRef { node: id, port: p.name.clone() })
        })
    }

    /// Resolution and format of the texture produced by `id` (`None` if the node produces
    /// no texture), for a project resolution `project`. `upstream` gives those of the
    /// upstream nodes already resolved: the engine uses it by following the topological order.
    pub fn resolve_texture_output(
        &self,
        id: NodeId,
        project: [u32; 2],
        upstream: impl Fn(NodeId) -> Option<TextureOutput>,
    ) -> Option<TextureOutput> {
        let n = self.node(id)?;
        if !registry().get(&n.kind)?.produces_texture() {
            return None;
        }
        let format = TextureFormat::from_int(self.int_param(id, PARAM_FORMAT).unwrap_or(0));
        let [pl, ph] = project;
        let (width, height) = match ResolutionMode::from_int(self.int_param(id, PARAM_RESOLUTION).unwrap_or(0)) {
            ResolutionMode::Project => (pl, ph),
            ResolutionMode::Fixed => {
                let c = |p| self.int_param(id, p).unwrap_or(1).clamp(1, SIDE_MAX as i32) as u32;
                (c(PARAM_WIDTH), c(PARAM_HEIGHT))
            }
            ResolutionMode::Inherited => {
                let base = match self.first_texture_input(id).and_then(upstream) {
                    Some(s) => (s.width, s.height),
                    None => (pl, ph),
                };
                self.framed(id, base)
            }
        };
        Some(TextureOutput { width, height, format })
    }

    /// Value of a parameter (the node one, otherwise the registry default).
    fn param_value(&self, id: NodeId, param: &str) -> Option<ParamValue> {
        let n = self.node(id)?;
        match n.params.get(param) {
            Some(v) => Some(v.clone()),
            None => registry().get(&n.kind)?.param(param).map(|p| p.default.clone()),
        }
    }

    /// Size `base` adjusted to the crop of the node, if it has one (otherwise `base` as is).
    fn framed(&self, id: NodeId, (width, height): (u32, u32)) -> (u32, u32) {
        let Some(framing) = self.node(id).and_then(|n| registry().get(&n.kind)).and_then(|d| d.framing.clone()) else {
            return (width, height);
        };
        let proportion = |param: &str| match self.param_value(id, param) {
            Some(ParamValue::Float(f)) => f,
            Some(ParamValue::Int(i)) => i as f32,
            _ => 0.0,
        };
        let l = (width as f32 * (1.0 - proportion(&framing.left) - proportion(&framing.right)).max(0.0)).round();
        let h = (height as f32 * (1.0 - proportion(&framing.top) - proportion(&framing.bottom)).max(0.0)).round();
        ((l as u32).clamp(1, SIDE_MAX), (h as u32).clamp(1, SIDE_MAX))
    }

    /// Like [`Graph::resolve_texture_output`] with the project resolution, resolving the
    /// upstream recursively.
    pub fn texture_output(&self, id: NodeId) -> Option<TextureOutput> {
        self.resolve_texture_output(id, self.resolution(), |upstream| self.texture_output(upstream))
    }
}
