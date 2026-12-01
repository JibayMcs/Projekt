//! Material: dresses a geometry (color, color texture, emission, roughness,
//! vertex displacement by a texture, optional WGSL shader) for the Render 3D node.

use super::geometry_common::{OUTPUT, float_param};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("geometry.material", "Matériau", "Geometrie")
        .with_input("geometry", PortType::Geometry)
        .with_optional_input("color", PortType::Texture)
        .with_optional_input("emission", PortType::Texture)
        .with_optional_input("displacement", PortType::Texture)
        .with_output(OUTPUT, PortType::Geometry)
        .with_param(ParamDef::new("color", "Couleur", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(ParamDef::new("emission_color", "Couleur d'émission", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(float_param("emission_intensity", "Intensité d'émission (0 : aucune)", 0.0, 0.0, 100.0))
        .with_param(float_param("roughness", "Rugosité (0 brillant, 1 mat)", 0.5, 0.0, 1.0))
        .with_param(float_param("displacement", "Déplacement des sommets (unités)", 0.0, -100.0, 100.0))
        .with_param(ParamDef::new(
            "shader",
            "Shader WGSL (fn materiau(s: Surface) -> Surface, vide : aucun)",
            ParamValue::Text(String::new()),
        ))
}

define_node!(definition);
