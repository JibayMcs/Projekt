//! Grid layout: up to 16 textures side by side in one image.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

/// Inputs declared by the node (more appear as they get used, see
/// `NodeKindDef::growing_input`). The engine lays out the first 16 linked ones.
const SHOWN_INPUTS: u32 = 2;

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.layout", "texture")
        .with_growing_inputs("input", PortType::Texture, SHOWN_INPUTS)
        .with_output("output", PortType::Texture)
        // 0: as many columns as needed for a grid close to a square.
        .with_param(ParamDef::new("columns", ParamValue::Int(0)).range(0.0, 16.0))
        .with_param(ParamDef::new("margin", ParamValue::Float(0.0)).range(0.0, 1000.0).unit("px"))
        .with_param(ParamDef::new("gap", ParamValue::Float(0.0)).range(0.0, 1000.0).unit("px"))
        .with_param(ParamDef::new("background", ParamValue::Color([0.0, 0.0, 0.0, 1.0])))
        // 0 fill (cropped), 1 contain, 2 stretch.
        .with_param(ParamDef::new("fit", ParamValue::Int(0)).choices(3))
}

define_node!(definition);

#[cfg(test)]
mod tests {
    use crate::{Command, Graph, NodeId};

    fn add(g: &mut Graph, kind: &str) -> NodeId {
        g.apply(Command::AddNode { kind: kind.into(), position: [0.0; 2], name: None }).unwrap().created.unwrap()
    }

    #[test]
    fn the_inputs_grow_with_their_use() {
        let mut g = Graph::new();
        let (color, layout) = (add(&mut g, "texture.color"), add(&mut g, "texture.layout"));
        let names = |g: &Graph| g.inputs_of(layout).into_iter().map(|p| p.name).collect::<Vec<_>>();
        assert_eq!(names(&g), ["input1", "input2"]);
        for (port, count) in [("input1", 2), ("input2", 3), ("input3", 4), ("input16", 17)] {
            g.apply(Command::Connect { from: (color, "output".into()), to: (layout, port.into()) }).unwrap();
            assert_eq!(names(&g).len(), count, "after {port}");
        }
    }
}
