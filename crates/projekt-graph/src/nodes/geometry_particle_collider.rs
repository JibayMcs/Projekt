//! An obstacle of the 3D particles: plane, sphere or box. Chained with the forces, up to the
//! `forces` input of `geometry.particles`.

use super::geometry_common::{OUTPUT, float_param};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("geometry.particle_collider", "geometry")
        .with_optional_input("forces", PortType::Geometry)
        .with_output(OUTPUT, PortType::Geometry)
        // Plane, sphere, box.
        .with_param(ParamDef::new("type", ParamValue::Int(0)).choices(3))
        .with_param(float_param("position_x", 0.0, -1000.0, 1000.0))
        .with_param(float_param("position_y", 0.0, -1000.0, 1000.0))
        .with_param(float_param("position_z", 0.0, -1000.0, 1000.0))
        // Side of a plane the particles stay on.
        .with_param(ParamDef::new("normal", ParamValue::Vec3([0.0, 1.0, 0.0])).range(-1.0, 1.0))
        .with_param(float_param("radius", 1.0, 0.001, 1000.0))
        .with_param(ParamDef::new("size", ParamValue::Vec3([1.0; 3])).range(0.001, 1000.0))
        .with_param(float_param("rotation_x", 0.0, -360.0, 360.0).unit("°"))
        .with_param(float_param("rotation_y", 0.0, -360.0, 360.0).unit("°"))
        .with_param(float_param("rotation_z", 0.0, -360.0, 360.0).unit("°"))
        // Holds the particles inside the shape instead of outside.
        .with_param(ParamDef::new("inside", ParamValue::Bool(false)))
        // Distance kept from the surface (the radius of the particles).
        .with_param(float_param("offset", 0.0, 0.0, 100.0))
        // Share of the speed given back.
        .with_param(float_param("bounce", 0.5, 0.0, 1.0))
        .with_param(float_param("friction", 0.1, 0.0, 10.0))
        .with_param(ParamDef::new("kill", ParamValue::Bool(false)))
}

define_node!(definition);
