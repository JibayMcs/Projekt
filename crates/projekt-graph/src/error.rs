//! Graph validation errors.

use projekt_i18n::t;

use crate::panel::{PanelId, WidgetId};
use crate::{CommentId, NodeId, PortType, PresetId};

/// Reason why a command or a load is rejected.
#[derive(Debug, Clone, PartialEq)]
pub enum GraphError {
    UnknownNodeKind(String),
    UnknownNode(NodeId),
    NodeExists(NodeId),
    UnknownPort { node: NodeId, port: String },
    IncompatibleTypes { from: PortType, to: PortType },
    InputOccupied { node: NodeId, port: String },
    Cycle,
    LinkNotFound,
    UnknownParam { kind: String, param: String },
    WrongValueType(String),
    OutOfRange(String),
    TooManyPoints(String),
    NotFinite,
    EmptyName,
    UnsupportedVersion(u32),
    InconsistentId(NodeId),
    InconsistentCounter { next: u64, max: u64 },
    InvalidResolution([u32; 2]),
    ParamNotBindable(String),
    SourceWithoutChannels(NodeId),
    EmptyChannel,
    BindingNotFound(String),
    UnknownComment(CommentId),
    CommentExists(CommentId),
    InconsistentComment(CommentId),
    InvalidSize,
    PathNotFound(String),
    AmbiguousPath(String),
    NotAComponent(NodeId),
    InvalidParent(NodeId),
    PortOutsideComponent,
    PortExists(String),
    EmptySelection,
    PortNotGroupable,
    DifferentLevels,
    BindingCrossesBoundary,
    LinkCrossesBoundary,
    ParamAlreadyExposed,
    ExposureNotFound(String),
    LegacyFormat(u32),
    Json(String),
    UnknownPreset(PresetId),
    PresetExists(PresetId),
    InconsistentPreset(PresetId),
    InvalidFade(f32),
    UnknownPanel(PanelId),
    PanelExists(PanelId),
    UnknownWidget(WidgetId),
    WidgetExists(WidgetId),
    /// Invalid widget or panel layout (the message says why).
    InvalidWidget(String),
}

/// The message is the French text of the catalog (`error.graph.*`).
impl std::fmt::Display for GraphError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::UnknownNodeKind(v) => t!("error.graph.unknown_node_kind", v = v),
            Self::UnknownNode(v) => t!("error.graph.unknown_node", v = format!("{:?}", v)),
            Self::NodeExists(v) => t!("error.graph.node_exists", v = format!("{:?}", v)),
            Self::UnknownPort { node, port } => t!("error.graph.unknown_port", node = format!("{:?}", node), port = port),
            Self::IncompatibleTypes { from, to } => t!("error.graph.incompatible_types", from = type_name(*from), to = type_name(*to)),
            Self::InputOccupied { node, port } => t!("error.graph.input_occupied", node = format!("{:?}", node), port = port),
            Self::Cycle => t!("error.graph.cycle"),
            Self::LinkNotFound => t!("error.graph.link_not_found"),
            Self::UnknownParam { kind, param } => t!("error.graph.unknown_param", kind = kind, param = param),
            Self::WrongValueType(v) => t!("error.graph.wrong_value_type", v = v),
            Self::OutOfRange(v) => t!("error.graph.out_of_range", v = v),
            Self::TooManyPoints(v) => t!("error.graph.too_many_points", v = v),
            Self::NotFinite => t!("error.graph.not_finite"),
            Self::EmptyName => t!("error.graph.empty_name"),
            Self::UnsupportedVersion(v) => t!("error.graph.unsupported_version", v = v),
            Self::InconsistentId(v) => t!("error.graph.inconsistent_id", v = format!("{:?}", v)),
            Self::InconsistentCounter { next, max } => t!("error.graph.inconsistent_counter", next = next, max = max),
            Self::InvalidResolution(v) => t!("error.graph.invalid_resolution", width = v[0], height = v[1]),
            Self::ParamNotBindable(v) => t!("error.graph.param_not_bindable", v = v),
            Self::SourceWithoutChannels(v) => t!("error.graph.source_without_channels", v = format!("{:?}", v)),
            Self::EmptyChannel => t!("error.graph.empty_channel"),
            Self::BindingNotFound(v) => t!("error.graph.binding_not_found", v = v),
            Self::UnknownComment(v) => t!("error.graph.unknown_comment", v = format!("{:?}", v)),
            Self::CommentExists(v) => t!("error.graph.comment_exists", v = format!("{:?}", v)),
            Self::InconsistentComment(v) => t!("error.graph.inconsistent_comment", v = format!("{:?}", v)),
            Self::InvalidSize => t!("error.graph.invalid_size"),
            Self::PathNotFound(v) => t!("error.graph.path_not_found", v = v),
            Self::AmbiguousPath(v) => t!("error.graph.ambiguous_path", v = v),
            Self::NotAComponent(v) => t!("error.graph.not_a_component", v = format!("{:?}", v)),
            Self::InvalidParent(v) => t!("error.graph.invalid_parent", v = format!("{:?}", v)),
            Self::PortOutsideComponent => t!("error.graph.port_outside_component"),
            Self::PortExists(v) => t!("error.graph.port_exists", v = v),
            Self::EmptySelection => t!("error.graph.empty_selection"),
            Self::PortNotGroupable => t!("error.graph.port_not_groupable"),
            Self::DifferentLevels => t!("error.graph.different_levels"),
            Self::BindingCrossesBoundary => t!("error.graph.binding_crosses_boundary"),
            Self::LinkCrossesBoundary => t!("error.graph.link_crosses_boundary"),
            Self::ParamAlreadyExposed => t!("error.graph.param_already_exposed"),
            Self::ExposureNotFound(v) => t!("error.graph.exposure_not_found", v = v),
            Self::LegacyFormat(v) => t!("error.graph.legacy_format", v = v),
            Self::Json(v) => t!("error.graph.json", v = v),
            Self::UnknownPreset(v) => t!("error.graph.unknown_preset", v = v.0),
            Self::PresetExists(v) => t!("error.graph.preset_exists", v = v.0),
            Self::InconsistentPreset(v) => t!("error.graph.inconsistent_preset", v = v.0),
            Self::InvalidFade(v) => t!("error.graph.invalid_fade", v = v, max = crate::Cue::FADE_MAX),
            Self::UnknownPanel(v) => t!("error.graph.unknown_panel", v = v.0),
            Self::PanelExists(v) => t!("error.graph.panel_exists", v = v.0),
            Self::UnknownWidget(v) => t!("error.graph.unknown_widget", v = v.0),
            Self::WidgetExists(v) => t!("error.graph.widget_exists", v = v.0),
            Self::InvalidWidget(v) => t!("error.graph.invalid_widget", v = v),
        };
        f.write_str(&text)
    }
}

impl std::error::Error for GraphError {}

/// French name of a port type, from the catalog (`theme.port_type.*`).
fn type_name(t: crate::PortType) -> String {
    match t {
        crate::PortType::Texture => t!("theme.port_type.texture"),
        crate::PortType::Channels => t!("theme.port_type.channels"),
        crate::PortType::Geometry => t!("theme.port_type.geometry"),
        crate::PortType::Value => t!("theme.port_type.value"),
    }
}
