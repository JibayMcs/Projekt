//! Outlines: edges (Sobel) or luminance contour lines, in a chosen color.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.outlines", "Contours", "Texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(
            ParamDef::new("mode", "Mode", ParamValue::Int(0)).choices(&["Bords (Sobel)", "Lignes de niveau"]),
        )
        .with_param(ParamDef::new("thickness", "Épaisseur (pixels)", ParamValue::Float(1.0)).range(0.5, 8.0))
        .with_param(ParamDef::new("threshold", "Seuil des bords (0 à 1)", ParamValue::Float(0.2)).range(0.0, 1.0))
        .with_param(ParamDef::new("levels", "Nombre de lignes de niveau", ParamValue::Int(8)).range(1.0, 64.0))
        .with_param(
            ParamDef::new("scroll", "Défilement (niveaux par seconde)", ParamValue::Float(0.0)).range(-10.0, 10.0),
        )
        .with_param(ParamDef::new("color", "Couleur des traits", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(ParamDef::new("background", "Couleur de fond", ParamValue::Color([0.0, 0.0, 0.0, 1.0])))
}

define_node!(definition);
