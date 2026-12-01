//! Light: ambient, directional (sun) or point, with color and intensity.
//! Its output links to a `light` input of the Render 3D node.

use super::geometry_common::{OUTPUT, float_param};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("geometry.light", "Lumière", "Geometrie")
        .with_output(OUTPUT, PortType::Geometry)
        .with_param(ParamDef::new("type", "Genre", ParamValue::Int(1)).choices(&["Ambiante", "Directionnelle", "Ponctuelle"]))
        .with_param(ParamDef::new("color", "Couleur", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(float_param("intensity", "Intensité", 1.0, 0.0, 1000.0))
        .with_param(
            ParamDef::new("direction", "Direction des rayons (directionnelle)", ParamValue::Vec3([-0.4, -0.7, -0.6]))
                .range(-1000.0, 1000.0),
        )
        .with_param(
            ParamDef::new("position", "Position (ponctuelle)", ParamValue::Vec3([3.0, 3.0, 3.0])).range(-10000.0, 10000.0),
        )
        .with_param(float_param("range", "Portée (ponctuelle : intensité divisée par deux)", 10.0, 0.01, 10000.0))
}

define_node!(definition);
