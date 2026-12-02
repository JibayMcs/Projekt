//! `channels.mouse`: pointer position over the output window (`x`, `y` in 0..1, origin at the top
//! left, or bottom left with `invert_y`) and the buttons `left`, `right`, `middle` (0 or 1). When
//! the pointer is outside the window, the node keeps its last position.

use crate::{Context, OpResult, Operator, operator};

#[derive(Default)]
struct Mouse {
    /// Last known pointer position, normalised.
    position: [f32; 2],
}

impl Operator for Mouse {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let input = ctx.input_frame();
        if let Some(position) = input.mouse {
            self.position = position;
        }
        let y = if ctx.params.bool("invert_y") { 1.0 - self.position[1] } else { self.position[1] };
        let [left, right, middle] = input.buttons.map(|b| if b { 1.0 } else { 0.0 });
        Ok(OpResult::Channels(vec![
            ("x".into(), self.position[0]),
            ("y".into(), y),
            ("left".into(), left),
            ("right".into(), right),
            ("middle".into(), middle),
        ]))
    }
}

operator!("channels.mouse", Mouse);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use crate::InputFrame;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    #[test]
    fn position_and_buttons_from_simulated_events() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let m = add_node(&mut g, "channels.mouse");
        e.set_input(InputFrame { serial: 1, mouse: Some([0.25, 0.75]), buttons: [true, false, true], ..InputFrame::default() });
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_eq!((channel(&e, m, "x"), channel(&e, m, "y")), (0.25, 0.75));
        assert_eq!((channel(&e, m, "left"), channel(&e, m, "right"), channel(&e, m, "middle")), (1.0, 0.0, 1.0));
    }

    #[test]
    fn keeps_the_last_position_outside_the_window() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let m = add_node(&mut g, "channels.mouse");
        e.set_input(InputFrame { serial: 1, mouse: Some([0.5, 0.5]), ..InputFrame::default() });
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        e.set_input(InputFrame { serial: 2, mouse: None, ..InputFrame::default() });
        e.evaluate(g.graph(), 1.0, &[m]).unwrap();
        assert_eq!((channel(&e, m, "x"), channel(&e, m, "left")), (0.5, 0.0));
    }

    #[test]
    fn invert_y_flips_the_vertical_axis() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let m = add_node(&mut g, "channels.mouse");
        param(&mut g, m, "invert_y", ParamValue::Bool(true));
        e.set_input(InputFrame { serial: 1, mouse: Some([0.0, 0.2]), ..InputFrame::default() });
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert!((channel(&e, m, "y") - 0.8).abs() < 1e-6);
    }
}
