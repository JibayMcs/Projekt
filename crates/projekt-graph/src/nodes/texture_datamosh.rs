//! Datamosh: reproduces datamoshing (removal of keyframes). The previous image
//! keeps being displaced by the motion of the new one: the pixels "flow".

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.datamosh", "Datamosh", "Texture")
        .with_input("input", PortType::Texture)
        // Codec vectors (`motion` output of the Video node). Without a link, the motion is
        // estimated on the GPU between the current and the previous image.
        .with_optional_input("motion", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(
            ParamDef::new("freeze", "Figer (0 = image normale, 1 = plus d'image clé)", ParamValue::Float(1.0))
                .range(0.0, 1.0),
        )
        .with_param(
            ParamDef::new("intensity", "Intensité du mouvement (0 à 2)", ParamValue::Float(1.0)).range(0.0, 2.0),
        )
        .with_param(
            ParamDef::new("amplification", "Amplification du mouvement (0 à 20)", ParamValue::Float(1.0))
                .range(0.0, 20.0),
        )
        .with_param(
            ParamDef::new("block_size", "Taille des blocs", ParamValue::Int(0)).choices(&["8 x 8", "16 x 16"]),
        )
        // Resolution of the image on which the motion is estimated (no effect with the
        // `motion` input). 1/8: faster and coarser estimation.
        .with_param(
            ParamDef::new("motion_quality", "Qualité du mouvement", ParamValue::Int(1))
                .choices(&["1/4 (fin)", "1/8 (rapide)"]),
        )
        .with_param(
            ParamDef::new("blend","Mélange avec l'image réelle (0 à 1)", ParamValue::Float(0.0)).range(0.0, 1.0),
        )
        .with_param(
            ParamDef::new("injection", "Injection de blocs de l'image courante (probabilité)", ParamValue::Float(0.0))
                .range(0.0, 1.0),
        )
        .with_param(
            ParamDef::new("smoothing", "Lissage du mouvement estimé (0 à 1)", ParamValue::Float(0.5)).range(0.0, 1.0),
        )
        // While true, the current image is fed back in (keyframe): to be driven by a
        // pulse, for example a kick.
        .with_param(ParamDef::new("reset", "Réinitialiser (image clé)", ParamValue::Bool(false)))
}

define_node!(definition);
