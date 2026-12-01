//! Playback of a video file (hardware decoding if possible, on a dedicated thread).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.video", "Vidéo", "Texture")
        .with_output("output", PortType::Texture)
        // Only rendered with motion vectors enabled: RG16Float, displacement in pixels of the
        // video per block (x, y), grid of 8-pixel cells spread over the image.
        .with_output("motion", PortType::Texture)
        .with_param(ParamDef::new("file", "Fichier vidéo (chemin relatif au projet)", ParamValue::Text(String::new())))
        .with_param(ParamDef::new("playing", "Lecture", ParamValue::Bool(true)))
        .with_param(ParamDef::new("loop", "Boucle", ParamValue::Bool(true)))
        .with_param(ParamDef::new("speed", "Vitesse (0 à 8)", ParamValue::Float(1.0)).range(0.0, 8.0))
        .with_param(
            ParamDef::new("offset", "Décalage (secondes)", ParamValue::Float(0.0)).range(-3600.0, 3600.0).unit("s"),
        )
        .with_param(
            ParamDef::new("time_mode", "Mode de temps", ParamValue::Int(0)).choices(&["Libre", "Calé sur l'horloge du projet"]),
        )
        .with_param(
            ParamDef::new("fit", "Ajustement", ParamValue::Int(0)).choices(&["Remplir", "Tout montrer", "Étirer"]),
        )
        .with_param(
            ParamDef::new("acceleration", "Accélérateur", ParamValue::Int(0))
                .choices(&["Auto", "NVDEC (CUDA)", "D3D11VA", "VAAPI", "Logiciel"]),
        )
        .with_param(ParamDef::new(
            "motion_vectors",
            "Vecteurs de mouvement (décodage logiciel, sortie « mouvement »)",
            ParamValue::Bool(false),
        ))
}

define_node!(definition);
