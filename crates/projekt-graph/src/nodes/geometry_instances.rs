//! Instances: copies a geometry onto a grid, a circle, a sphere, random positions
//! or orbits (planets, pendulums). The mesh stays shared: only the
//! matrices and colors of the instances are computed.

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.instances", "Instances")
            .with_input("input", PortType::Geometry)
            .with_param(
                ParamDef::new("layout", "Disposition", ParamValue::Int(0))
                    .choices(&["Grille", "Cercle", "Sphère", "Aléatoire", "Orbites"]),
            )
            .with_param(int_param("count", "Nombre (cercle, sphère, aléatoire, orbites ; 1 à 100000)", 12, 1, 100_000))
            .with_param(int_param("grid_x", "Grille : copies en X (1 à 200)", 4, 1, 200))
            .with_param(int_param("grid_y", "Grille : copies en Y (1 à 200)", 1, 1, 200))
            .with_param(int_param("grid_z", "Grille : copies en Z (1 à 200)", 4, 1, 200))
            .with_param(float_param("spacing", "Grille : espacement", 2.0, 0.0, 1000.0))
            .with_param(float_param("radius", "Rayon (cercle, sphère, aléatoire, première orbite)", 3.0, 0.0, 10000.0))
            .with_param(int_param("seed", "Graine du hasard", 1, 0, 1_000_000))
            .with_param(float_param("scale", "Échelle de chaque copie", 1.0, 0.0, 1000.0))
            .with_param(float_param("scale_variation", "Variation d'échelle au hasard (0 à 1)", 0.0, 0.0, 1.0))
            .with_param(
                ParamDef::new("orientation", "Tourner les copies vers le centre", ParamValue::Bool(false)),
            )
            .with_param(ParamDef::new("color", "Couleur de la première copie", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
            .with_param(ParamDef::new("end_color", "Couleur de la dernière copie", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
            .with_param(
                ParamDef::new("motion", "Orbites : mouvement", ParamValue::Int(0)).choices(&["Orbite", "Pendule"]),
            )
            .with_param(float_param("radius_step", "Orbites : écart de rayon entre deux copies", 1.0, 0.0, 10000.0))
            .with_param(
                float_param("speed", "Orbites : vitesse de la première copie (degrés par seconde)", 30.0, -3600.0, 3600.0)
                    .unit("°/s"),
            )
            .with_param(float_param("speed_law", "Orbites : exposant du rayon sur la vitesse (1,5 : Képler)", 1.5, 0.0, 4.0))
            .with_param(
                float_param("tilt", "Orbites : inclinaison maximale (degrés)", 0.0, 0.0, 180.0).unit("°"),
            )
            .with_param(
                float_param("amplitude", "Pendule : amplitude (degrés)", 45.0, 0.0, 180.0).unit("°"),
            ),
    )
}

define_node!(definition);
