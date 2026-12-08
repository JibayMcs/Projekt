//! Render 3D: several objects (geometry, with a material if needed), lights and a
//! camera, rendered with depth, fog, glow of emissive objects and MSAA.

use super::channels_camera3d::add_camera_params;
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

/// Object inputs declared by the node (more appear as they get used, see
/// `NodeKindDef::growing_input`) and number of light inputs.
const SHOWN_OBJECTS: u32 = 16;
const MAX_LIGHTS: usize = 4;

fn definition() -> NodeKindDef {
    let mut def = NodeKindDef::new("texture.render3d", "texture")
        .with_growing_inputs("object", PortType::Geometry, SHOWN_OBJECTS);
    for i in 1..=MAX_LIGHTS {
        def = def.with_optional_input(&format!("light{i}"), PortType::Geometry);
    }
    def = def
        .with_optional_input("camera", PortType::Channels)
        .with_optional_input("environment", PortType::Texture)
        .with_output("output", PortType::Texture)
        // Linear depth normalized between `near` (0) and `far` (1), in the R, G and B channels.
        .with_output("depth", PortType::Texture)
        // 0 perspective, 1 equirectangular 360, 2 fisheye (dome), 3 cubemap cross: the last
        // three render six faces from the camera position (see `texture.projection`).
        .with_param(ParamDef::new("projection", ParamValue::Int(0)).choices(4))
        .with_param(ParamDef::new("fisheye_angle", ParamValue::Float(180.0)).range(180.0, 360.0).unit("°"))
        .with_param(ParamDef::new("depth", ParamValue::Bool(true)))
        .with_param(ParamDef::new("near", ParamValue::Float(0.05)).range(0.0001, 100.0))
        .with_param(ParamDef::new("far", ParamValue::Float(200.0)).range(1.0, 100000.0))
        .with_param(ParamDef::new("background", ParamValue::Color([0.02, 0.02, 0.04, 1.0])))
        .with_param(
            ParamDef::new("environment_intensity", ParamValue::Float(1.0)).range(0.0, 20.0),
        )
        // Turns the environment (background and lighting) around the vertical axis.
        .with_param(ParamDef::new("environment_rotation", ParamValue::Float(0.0)).range(-180.0, 180.0).unit("°"))
        // The environment is drawn behind the objects (the sky); otherwise the background color.
        .with_param(ParamDef::new("environment_background", ParamValue::Bool(true)))
        .with_param(ParamDef::new("fog", ParamValue::Float(0.0)).range(0.0, 5.0))
        .with_param(ParamDef::new("fog_color", ParamValue::Color([0.05, 0.06, 0.09, 1.0])))
        .with_param(ParamDef::new("halo", ParamValue::Float(0.6)).range(0.0, 10.0))
        .with_param(
            ParamDef::new("halo_radius", ParamValue::Float(16.0)).range(1.0, 200.0).unit("px"),
        )
        .with_param(ParamDef::new("msaa", ParamValue::Int(1)).choices(2))
        .with_param(ParamDef::new(
            "default_lighting",
            ParamValue::Bool(true),
        ));
    add_camera_params(def)
}

define_node!(definition);

#[cfg(test)]
mod tests {
    use crate::{Command, Graph, MAX_NUMBERED_INPUTS, NodeId, registry};

    fn add(g: &mut Graph, kind: &str) -> NodeId {
        g.apply(Command::AddNode { kind: kind.into(), position: [0.0; 2], name: None }).unwrap().created.unwrap()
    }

    #[test]
    fn the_object_inputs_grow_with_their_use() {
        let def = registry().get("texture.render3d").unwrap();
        assert_eq!(def.growing_index("object17"), Some(17));
        for other in ["object017", "object0", "light1", &format!("object{}", MAX_NUMBERED_INPUTS + 1)] {
            assert_eq!(def.growing_index(other), None, "{other}");
        }

        let mut g = Graph::new();
        let (cube, render) = (add(&mut g, "geometry.cube"), add(&mut g, "texture.render3d"));
        let names = |g: &Graph| g.inputs_of(render).into_iter().map(|p| p.name).collect::<Vec<_>>();
        let declared = names(&g);
        assert_eq!(declared.len(), def.inputs.len());
        let connect = |port: &str| Command::Connect { from: (cube, "output".into()), to: (render, port.into()) };
        g.apply(connect("object15")).unwrap();
        assert_eq!(names(&g), declared, "no new input while the last declared one is free");
        let applied = g.apply(connect("object40")).unwrap();
        let grown = names(&g);
        assert_eq!(grown.len(), declared.len() + 25, "up to one past the last linked one");
        assert_eq!(&grown[15..19], ["object16", "object17", "object18", "object19"]);
        assert_eq!(&grown[40..42], ["object41", "light1"]);
        g.apply(applied.inverse).unwrap();
        assert_eq!(names(&g), declared);
        assert!(g.apply(connect("object0")).is_err());
    }
}
