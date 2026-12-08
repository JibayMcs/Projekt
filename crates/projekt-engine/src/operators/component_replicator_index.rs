//! `component.replicator_index`: the index of the copy of a replicator template, as channels
//! (`index`, `count`, `fraction`). The replicator writes `index` and `count` on each copy when
//! the graph is flattened (see `projekt_graph::replicator`).

use projekt_graph::replicator::{PARAM_COUNT, PARAM_INDEX};

use crate::{Context, OpResult, Operator, operator};

#[derive(Default)]
struct ReplicatorIndex;

/// Channels of the copy `index` out of `count`.
fn channels(index: i32, count: i32) -> Vec<(String, f32)> {
    let count = count.max(1);
    let index = index.clamp(0, count - 1);
    let fraction = if count > 1 { index as f32 / (count - 1) as f32 } else { 0.0 };
    vec![("index".into(), index as f32), ("count".into(), count as f32), ("fraction".into(), fraction)]
}

impl Operator for ReplicatorIndex {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        Ok(OpResult::Channels(channels(ctx.params.int(PARAM_INDEX), ctx.params.int(PARAM_COUNT))))
    }
}

operator!("component.replicator_index", ReplicatorIndex);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::component::{KIND_OUTPUT, PARAM_TYPE, PORT_INNER_OUTPUT, int_of_type};
    use projekt_graph::replicator::{KIND_INDEX, KIND_REPLICATOR, PARAM_COPIES, PARAM_TEMPLATE, is_synthetic};
    use projekt_graph::{Command, Graph, History, ParamValue, PortType};

    #[test]
    fn index_channels() {
        assert_eq!(super::channels(0, 1), [("index".to_string(), 0.0), ("count".to_string(), 1.0), ("fraction".to_string(), 0.0)]);
        assert_eq!(super::channels(3, 5)[2].1, 0.75);
    }

    #[test]
    fn each_copy_is_evaluated_with_its_index() {
        let Some(mut e) = engine() else { return };
        let mut h = History::new(Graph::new());
        let index = add_node(&mut h, KIND_INDEX);
        let t = h.apply(Command::Group { nodes: vec![index], name: Some("Model".into()) }).unwrap().created.unwrap();
        let cmd = h.graph().add_command(KIND_OUTPUT, [0.0, 0.0], Some(t)).unwrap();
        let Command::RestoreNode { node, .. } = &cmd else { panic!("a port is restored") };
        let out = node.id;
        h.apply(cmd).unwrap();
        param(&mut h, out, PARAM_TYPE, ParamValue::Int(int_of_type(PortType::Channels)));
        h.apply(Command::Connect { from: (index, "output".into()), to: (out, PORT_INNER_OUTPUT.into()) }).unwrap();
        let r = add_node(&mut h, KIND_REPLICATOR);
        param(&mut h, r, PARAM_TEMPLATE, ParamValue::Int(t.0 as i32));
        param(&mut h, r, PARAM_COPIES, ParamValue::Int(3));
        let copies = |g: &Graph| {
            let e = g.expanded();
            let mut v: Vec<_> = e.nodes().filter(|n| n.kind == KIND_INDEX && is_synthetic(n.id)).map(|n| n.id).collect();
            v.sort();
            v
        };
        let ids = copies(h.graph());
        assert_eq!(ids.len(), 3);
        e.evaluate(h.graph(), 0.0, &ids).unwrap();
        let mut seen: Vec<f32> = ids.iter().map(|n| e.channels(*n)[0].1).collect();
        seen.sort_by(f32::total_cmp);
        assert_eq!(seen, [0.0, 1.0, 2.0]);
        assert!(ids.iter().all(|n| e.channels(*n)[1].1 == 3.0));
        // More copies: the new ones are evaluated, the old ones are reused.
        param(&mut h, r, PARAM_COPIES, ParamValue::Int(4));
        let ids4 = copies(h.graph());
        let report = e.evaluate(h.graph(), 0.0, &ids4).unwrap();
        assert_eq!(report.recomputed.len(), 4, "count changed on every copy");
        assert!(ids.iter().all(|n| ids4.contains(n)));
        // The template evaluated for itself keeps its own values.
        e.evaluate(h.graph(), 0.0, &[index]).unwrap();
        assert_eq!(e.channels(index)[0].1, 0.0);
        assert_eq!(e.channels(index)[1].1, 1.0);
    }

    #[test]
    fn the_merged_image_lays_out_the_copies() {
        let Some(mut e) = engine() else { return };
        let mut h = History::new(Graph::new());
        let color = add_node(&mut h, "texture.color");
        let t = h.apply(Command::Group { nodes: vec![color], name: Some("Model".into()) }).unwrap().created.unwrap();
        let cmd = h.graph().add_command(KIND_OUTPUT, [0.0, 0.0], Some(t)).unwrap();
        let Command::RestoreNode { node, .. } = &cmd else { panic!("a port is restored") };
        let (out, name) = (node.id, node.name.clone());
        h.apply(cmd).unwrap();
        h.apply(Command::Connect { from: (color, "output".into()), to: (out, PORT_INNER_OUTPUT.into()) }).unwrap();
        let r = add_node(&mut h, KIND_REPLICATOR);
        param(&mut h, r, PARAM_TEMPLATE, ParamValue::Int(t.0 as i32));
        param(&mut h, r, PARAM_COPIES, ParamValue::Int(3));
        let screen = add_node(&mut h, "output.screen");
        let copy1 = add_node(&mut h, "output.screen");
        h.apply(Command::Connect { from: (r, name.clone()), to: (screen, "input".into()) }).unwrap();
        h.apply(Command::Connect { from: (r, format!("{name}1")), to: (copy1, "input".into()) }).unwrap();
        let report = e.evaluate(h.graph(), 0.0, &[screen, copy1]).unwrap();
        assert!(e.error(screen).is_none(), "{:?}", e.error(screen));
        assert!(e.error(copy1).is_none(), "{:?}", e.error(copy1));
        let x = h.graph().expanded();
        let kinds: Vec<&str> = report.recomputed.iter().map(|n| x.node(*n).unwrap().kind.as_str()).collect();
        assert_eq!(kinds.iter().filter(|k| **k == "texture.color").count(), 3);
        assert_eq!(kinds.iter().filter(|k| **k == "texture.layout").count(), 1);
        // The template itself is not evaluated: nothing reads it.
        assert!(!e.evaluated(color));
    }
}
