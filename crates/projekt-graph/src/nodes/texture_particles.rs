//! GPU particles: up to a million particles emitted from the luminance of a texture.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn float_param(id: &str, label: &str, default: f32, min: f32, max: f32) -> ParamDef {
    ParamDef::new(id, label, ParamValue::Float(default)).range(min, max)
}

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.particles", "Particules", "Texture")
        .with_input("emission", PortType::Texture)
        .with_optional_input("field", PortType::Texture)
        .with_output("output", PortType::Texture)
        // Population and emission.
        .with_param(ParamDef::new("count", "Nombre de particules", ParamValue::Int(100_000)).range(1000.0, 1_000_000.0))
        .with_param(float_param("rate", "Taux d'émission (particules par seconde)", 30_000.0, 0.0, 2_000_000.0))
        .with_param(float_param("threshold", "Seuil de luminance d'émission", 0.05, 0.0, 0.99))
        .with_param(float_param("contrast", "Contraste d'émission (puissance)", 1.0, 0.1, 8.0))
        .with_param(float_param("life", "Durée de vie (s)", 3.0, 0.05, 30.0).unit("s"))
        .with_param(float_param("life_random", "Variation de la durée de vie", 0.3, 0.0, 1.0))
        .with_param(float_param("speed", "Vitesse initiale", 0.05, 0.0, 2.0))
        .with_param(float_param("speed_random", "Variation de la vitesse initiale", 0.5, 0.0, 1.0))
        // Forces.
        .with_param(float_param("noise_strength", "Bruit curl : force", 0.3, 0.0, 5.0))
        .with_param(float_param("noise_scale", "Bruit curl : échelle", 2.0, 0.1, 20.0))
        .with_param(float_param("noise_speed", "Bruit curl : vitesse d'animation", 0.3, -5.0, 5.0))
        .with_param(float_param("gravity_x", "Gravité horizontale", 0.0, -3.0, 3.0))
        .with_param(float_param("gravity_y", "Gravité verticale (positive vers le bas)", 0.0, -3.0, 3.0))
        .with_param(float_param("attractor_x", "Point d'attraction : x (0 à 1)", 0.5, 0.0, 1.0))
        .with_param(float_param("attractor_y", "Point d'attraction : y (0 à 1)", 0.5, 0.0, 1.0))
        .with_param(float_param("attraction", "Attraction vers le point (négatif : répulsion)", 0.0, -5.0, 5.0))
        .with_param(float_param("trail", "Traînée (freinage)", 0.5, 0.0, 10.0))
        .with_param(float_param("force_field", "Champ de vitesse : force", 1.0, -10.0, 10.0))
        .with_param(float_param("field_offset", "Champ de vitesse : décalage (0,5 pour une image 8 bits)", 0.0, 0.0, 1.0))
        // Explosion : front montant au-dessus de 0,5 (ex. attaque d'un kick).
        .with_param(float_param("explosion", "Explosion (se déclenche en passant au-dessus de 0,5)", 0.0, 0.0, 1.0))
        .with_param(
            ParamDef::new("explosion_count", "Explosion : particules émises", ParamValue::Int(50_000)).range(0.0, 1_000_000.0),
        )
        .with_param(float_param("explosion_speed", "Explosion : vitesse", 0.6, 0.0, 4.0))
        // Rendu.
        .with_param(ParamDef::new("render", "Rendu", ParamValue::Int(1)).choices(&["Points", "Sprites doux"]))
        .with_param(float_param("start_size", "Taille à la naissance (pixels)", 4.0, 1.0, 64.0))
        .with_param(float_param("end_size", "Taille à la mort (pixels)", 2.0, 1.0, 64.0))
        .with_param(float_param("fade_in", "Fondu d'apparition (part de la vie)", 0.1, 0.0, 1.0))
        .with_param(float_param("fade_out", "Fondu de disparition (part de la vie)", 0.5, 0.0, 1.0))
        .with_param(float_param("intensity", "Intensité", 0.6, 0.0, 20.0))
}

define_node!(definition);
