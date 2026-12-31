//! A cube aligned from end to end, with pointer and key events: vertices chosen in the window,
//! crosses put on the output where a known projector shows them.

use egui::{Event, vec2};
use projekt_engine::Engine;
use projekt_graph::projector_solve::project;
use projekt_graph::{Command, History, ParamValue};

use super::super::Framing;
use super::*;
use crate::mapping::{Mapping, Surface};
use crate::preview_modes::Clock;

const SIZE: (u32, u32) = (1920, 1080);
const ASPECT: f64 = 16.0 / 9.0;

fn screen() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 900.0))
}

/// The real projector, that the alignment must find.
fn truth() -> CameraSettings {
    CameraSettings { azimuth: 28.0, elevation: 14.0, distance: 5.0, fov: 38.0, shift_y: 0.1, target_y: 0.2, ..Default::default() }
}

fn corners() -> Vec<Vec3> {
    (0..8).map(|k| [0, 1, 2].map(|b| if k >> b & 1 == 0 { -0.5 } else { 0.5 })).collect()
}

struct Bench {
    ctx: Context,
    framing: Framing,
    mapping: Mapping,
    h: History,
    engine: Option<Engine>,
    render: NodeId,
    output: NodeId,
    clock: Clock,
    time: f64,
    modifiers: Modifiers,
    /// The pointer is on the output window, else on the window of the model.
    on_output: bool,
}

impl Bench {
    /// A cube seen by a Render 3D linked to an output, the window opened from the render.
    fn new(engine: Option<Engine>) -> Self {
        let mut h = History::new(Graph::new());
        let mut add = |kind: &str| sync::apply(&mut h, Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }, None).unwrap().unwrap();
        let (cube, render, output) = (add("geometry.cube"), add(points::RENDER), add("output.screen"));
        for (from, to, port) in [(cube, render, "object1"), (render, output, "input")] {
            sync::apply(&mut h, Command::Connect { from: (from, "output".into()), to: (to, port.into()) }, None).unwrap();
        }
        let mut framing = Framing::default();
        framing.align.objects = vec![Rc::new(Geometry::from_mesh(projekt_engine::geometry::cube([1.0; 3], 1)))];
        framing.align.open(render);
        let clock = Clock::new(Instant::now());
        let mut b = Self { ctx: Context::default(), framing, mapping: Mapping::default(), h, engine, render, output, clock, time: 0.0, modifiers: Modifiers::NONE, on_output: false };
        b.settle();
        b
    }

    fn node(&self) -> NodeId {
        points::aligned_of(self.h.graph(), self.render).unwrap()
    }

    fn list(&self) -> Vec<AlignPoint> {
        points::read(self.h.graph(), self.node()).unwrap()
    }

    fn state(&self) -> &State {
        self.framing.align.state.as_ref().unwrap()
    }

    fn status(&self) -> Status {
        Shared::of(&self.ctx).lock().status(self.h.graph(), self.node(), &self.list())
    }

    fn selected(&self) -> Vec<usize> {
        Shared::of(&self.ctx).lock().selected(self.node(), 99).into_iter().collect()
    }

    fn frame(&mut self, mut events: Vec<Event>) {
        self.time += 0.05;
        events.insert(0, Event::ModifiersChanged(self.modifiers));
        let input = egui::RawInput { screen_rect: Some(screen()), time: Some(self.time), events, ..Default::default() };
        let Self { ctx, framing, mapping, h, clock, on_output, .. } = self;
        let mut out = ctx.run_ui(input, |ui| {
            if *on_output {
                let out = mapping.show(ui, screen(), screen(), SIZE, h, true);
                assert!(out.errors.is_empty(), "{:?}", out.errors);
            } else {
                let env = Env { history: h, engine: None, texture: &|_| None, clock, time: 0.0 };
                let ctx = ui.ctx().clone();
                let errors = framing.show(&ctx, env);
                assert!(errors.is_empty(), "{errors:?}");
            }
        });
        out.textures_delta.clear();
    }

    /// Frames until the model is read, the clicks answered and the projector found.
    fn settle(&mut self) {
        let start = Instant::now();
        while start.elapsed().as_secs() < 20 {
            self.frame(vec![]);
            let busy = self.framing.align.models.values().any(Model::is_busy)
                // Only the window of the model takes these answers.
                || (!self.on_output && self.framing.align.state.as_ref().is_some_and(|s| s.click.is_busy() || s.hover.is_busy()))
                || Shared::of(&self.ctx).lock().is_solving(self.node());
            if !busy {
                return self.frame(vec![]);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("still busy");
    }

    fn button(&mut self, pos: Pos2, pressed: bool) {
        let modifiers = self.modifiers;
        self.frame(vec![Event::PointerMoved(pos), Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers }]);
    }

    fn click(&mut self, at: Pos2) {
        self.time += 1.0;
        self.button(at, true);
        self.button(at, false);
        self.settle();
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.time += 1.0;
        self.button(from, true);
        for k in 1..=4 {
            self.frame(vec![Event::PointerMoved(from + (to - from) * (k as f32 / 4.0))]);
        }
        self.button(to, false);
        self.settle();
    }

    fn key(&mut self, key: Key) {
        let modifiers = self.modifiers;
        for pressed in [true, false] {
            self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
        }
    }

    fn show_model(&mut self) {
        self.on_output = false;
        self.settle();
    }

    fn show_output(&mut self) {
        if !self.mapping.is_active(self.output) {
            self.mapping.start(self.h.graph(), self.output, &[self.render], Surface::Output);
        }
        self.on_output = true;
        self.settle();
    }

    /// Where a vertex is in the window of the model.
    fn vertex(&self, p: Vec3) -> Pos2 {
        let view = self.state().view_rect.unwrap();
        let a = self.framing.align.models[&self.node()].analysis.clone().unwrap();
        let lens = Lens::new(&self.state().view, f64::from(view.width() / view.height())).placed(a.center, a.radius);
        on_rect(view, lens.image(p).unwrap())
    }

    /// Where the real projector lights a vertex.
    fn real(&self, p: Vec3) -> Pos2 {
        on_rect(screen(), project(&truth(), ASPECT, p).unwrap())
    }

    /// Takes the corners of the cube the window shows (all but the hidden one), beside their
    /// exact place: they are snapped.
    fn take_corners(&mut self) {
        for p in corners().into_iter().filter(|p| *p != [-0.5; 3]) {
            let at = self.vertex(p) + vec2(3.0, -2.0);
            self.click(at);
        }
    }

    /// Puts every cross on its real place: first the point selected (the last one taken), then
    /// the others in the order of their numbers.
    fn place_crosses(&mut self) {
        self.show_output();
        let mut list = self.list();
        list.rotate_right(1);
        for p in list {
            let at = self.real(p.model);
            self.click(at);
        }
    }

    fn undo(&mut self) {
        self.h.undo().unwrap();
        self.settle();
    }
}

/// Largest distance (pixels) between the images of the cube by the projector found and the real one.
fn gap(found: &CameraSettings) -> f64 {
    let far = |p: Vec3| {
        let (a, b) = (project(found, ASPECT, p).unwrap(), project(&truth(), ASPECT, p).unwrap());
        ((a[0] - b[0]) * f64::from(SIZE.0)).hypot((a[1] - b[1]) * f64::from(SIZE.1))
    };
    corners().into_iter().map(far).fold(0.0, f64::max)
}

#[test]
fn a_cube_is_aligned_from_end_to_end_with_the_mouse() {
    let mut b = Bench::new(None);
    b.take_corners();
    let list = b.list();
    assert_eq!(list.len(), 7);
    for (p, wanted) in list.iter().zip(corners().into_iter().filter(|p| *p != [-0.5; 3])) {
        assert_eq!((p.model, p.place, p.off), (wanted, None, false), "snapped to the corner");
    }
    assert_eq!(b.status().missing, 6);
    b.place_crosses();
    let s = b.status();
    let found = s.solution().expect("aligned");
    assert!(found.valid && found.mean_error < 0.1, "{found:?}");
    assert!(gap(&found.settings) < 0.5, "{} px, {:?}", gap(&found.settings), found.settings);
    assert_eq!(s.suspect(), None);
}

#[test]
fn a_wrong_point_is_said_suspect_while_it_is_moved() {
    let mut b = Bench::new(None);
    b.take_corners();
    b.place_crosses();
    let before = b.list();
    let at = b.real(before[3].model);
    // Still pressed: the state is the one of the gesture.
    b.button(at, true);
    b.frame(vec![Event::PointerMoved(at + vec2(20.0, 5.0))]);
    b.frame(vec![Event::PointerMoved(at + vec2(45.0, 10.0))]);
    b.settle();
    let s = b.status();
    assert_eq!(s.suspect(), Some(3), "{:?}", s.result);
    assert!(s.lines().iter().any(|(t, c)| t.contains('4') && *c == theme::WARNING), "{:?}", s.lines());
    b.button(at + vec2(45.0, 10.0), false);
    b.settle();
    // Set aside from the window of the model: the others agree again.
    let (list, node) = (b.list(), b.node());
    points::edit(&mut b.h, node, None, points::on_point(&list, 3, |p| p.off = true)).unwrap();
    b.settle();
    assert!(b.list()[3].off);
    assert_eq!(b.status().suspect(), None);
    b.undo();
    // The whole drag is one step.
    b.undo();
    assert_eq!(b.list(), before);
}

#[test]
fn each_gesture_is_one_undo_step() {
    let mut b = Bench::new(None);
    let node = b.node();
    b.click(b.vertex([0.5, 0.5, 0.5]));
    b.click(b.vertex([0.5, -0.5, 0.5]));
    assert_eq!(b.selected(), [1]);
    // A second click on a vertex already taken selects its point.
    b.click(b.vertex([0.5, 0.5, 0.5]));
    assert_eq!((b.list().len(), b.selected()), (2, vec![0]));

    b.show_output();
    // Pressed on an empty place, then moved before the release: one step.
    b.drag(pos2(400.0, 300.0), pos2(500.0, 340.0));
    let place = |b: &Bench, i: usize| b.list()[i].place.unwrap();
    let near = |a: [f64; 2], x: f64, y: f64| (a[0] * 1600.0 - x).abs() < 0.01 && (a[1] * 900.0 - y).abs() < 0.01;
    assert!(near(place(&b, 0), 500.0, 340.0), "{:?}", b.list());
    b.drag(pos2(502.0, 341.0), pos2(602.0, 341.0));
    assert!(near(place(&b, 0), 600.0, 340.0), "the cross keeps its offset to the pointer");
    // Three arrows in a burst: 1 px of the output each, then 0.1 px with Shift.
    let from = place(&b, 0);
    b.key(Key::ArrowRight);
    b.key(Key::ArrowRight);
    b.modifiers = Modifiers::SHIFT;
    b.key(Key::ArrowDown);
    b.modifiers = Modifiers::NONE;
    let to = place(&b, 0);
    assert!(((to[0] - from[0]) * 1920.0 - 2.0).abs() < 1e-3 && ((to[1] - from[1]) * 1080.0 - 0.1).abs() < 1e-3);
    // Delete removes the selected cross with its point.
    b.frame(vec![Event::PointerMoved(pos2(50.0, 850.0))]);
    b.key(Key::Delete);
    assert_eq!(b.list().len(), 1);

    b.undo();
    assert_eq!(b.list()[0].place, Some(to));
    b.undo();
    assert_eq!(b.list()[0].place, Some(from));
    b.undo();
    assert!(near(place(&b, 0), 500.0, 340.0));
    b.undo();
    assert_eq!(b.list()[0].place, None);
    b.undo();
    assert_eq!(b.list().len(), 1);
    b.undo();
    assert!(b.list().is_empty());
    b.h.undo().unwrap();
    assert!(b.h.graph().node(node).is_none(), "the projector was made in one step");
}

#[test]
fn a_gesture_does_not_bring_back_what_changed_meanwhile() {
    let mut b = Bench::new(None);
    b.take_corners();
    b.show_output();
    let node = b.node();
    Shared::of(&b.ctx).lock().select(node, BTreeSet::from([0]));
    b.click(pos2(500.0, 340.0));
    b.button(pos2(500.0, 340.0), true);
    b.frame(vec![Event::PointerMoved(pos2(520.0, 340.0))]);
    // During the drag, someone else (MCP, undo) removes a point and sets another aside.
    points::edit(&mut b.h, node, None, |list| {
        list.pop();
        list[2].off = true;
    })
    .unwrap();
    b.frame(vec![Event::PointerMoved(pos2(560.0, 340.0))]);
    b.button(pos2(560.0, 340.0), false);
    let list = b.list();
    assert_eq!((list.len(), list[2].off), (6, true));
    assert!((list[0].place.unwrap()[0] * 1600.0 - 560.0).abs() < 0.01);
    let list_first = list[0].model;
    // The first point itself is gone: the drag moves none of the others.
    b.button(pos2(560.0, 340.0), true);
    b.frame(vec![Event::PointerMoved(pos2(570.0, 340.0))]);
    points::edit(&mut b.h, node, None, |list| list.retain(|p| p.model != list_first)).unwrap();
    let before = b.list();
    b.frame(vec![Event::PointerMoved(pos2(700.0, 340.0))]);
    assert_eq!(b.list(), before);
}

#[test]
fn a_point_is_given_another_vertex_and_the_view_turns() {
    let mut b = Bench::new(None);
    b.click(b.vertex([0.5, 0.5, 0.5]));
    b.show_output();
    b.click(pos2(500.0, 340.0));
    b.show_model();
    let place = b.list()[0].place;
    assert!(place.is_some());
    let model = b.list()[0].model;
    b.framing.align.state.as_mut().unwrap().replace = Some((0, model));
    b.click(b.vertex([-0.5, 0.5, 0.5]));
    assert_eq!(b.list(), [AlignPoint { model: [-0.5, 0.5, 0.5], place, off: false }]);
    assert!(b.state().replace.is_none());
    // A drag turns around the model, and takes nothing.
    let (view, before) = (b.state().view_rect.unwrap(), b.state().view);
    b.drag(view.center(), view.center() + vec2(120.0, 30.0));
    assert!(b.state().view != before && b.list().len() == 1);
    // Ctrl+Z over the view undoes, Delete removes the selected point.
    b.frame(vec![Event::PointerMoved(view.center())]);
    b.modifiers = Modifiers::COMMAND;
    b.key(Key::Z);
    b.modifiers = Modifiers::NONE;
    assert_eq!(b.list()[0].model, [0.5, 0.5, 0.5]);
    b.key(Key::Delete);
    assert!(b.list().is_empty());
}

/// The crosses and the wireframe are drawn by the interface: what the engine gives to NDI, Spout
/// and the exports is the same image with and without them, and the graph is not touched.
#[test]
fn the_marks_never_reach_the_image_of_the_output() {
    let Ok(mut engine) = Engine::new_headless() else { return };
    // Live, the projector is computed on its own thread: the two images would not be comparable.
    engine.set_synchronous(true);
    let mut b = Bench::new(Some(engine));
    b.take_corners();
    b.place_crosses();
    let image = |b: &mut Bench| {
        let (engine, output) = (b.engine.as_mut().unwrap(), b.output);
        engine.set_resolution(480, 270);
        engine.evaluate(b.h.graph(), 1.0, &[output]).unwrap();
        engine.read_rgba8(output).unwrap().into_raw()
    };
    b.mapping.stop();
    let without = image(&mut b);
    assert!(without.as_chunks::<4>().0.iter().any(|p| p != &without.as_chunks::<4>().0[0]), "the cube is drawn");
    let revision = b.h.graph().revision();
    b.show_model();
    b.show_output();
    b.frame(vec![Event::PointerMoved(pos2(800.0, 450.0))]);
    {
        let shared = Shared::of(&b.ctx);
        let state = shared.lock();
        assert!(state.wires.contains_key(&b.node()) && !state.wire_off, "the wireframe is shown");
        assert_eq!(state.crosses(Instant::now()), Some(b.node()));
    }
    assert_eq!(b.h.graph().revision(), revision);
    assert!(image(&mut b) == without);
}

#[test]
fn nothing_is_shown_without_a_render_and_the_window_closes_with_its_node() {
    let mut b = Bench::new(None);
    let node = b.node();
    sync::apply(&mut b.h, Command::Disconnect { from: (node, "output".into()), to: (b.render, "camera".into()) }, None).unwrap();
    b.framing.align.open(node);
    b.frame(vec![]);
    b.frame(vec![]);
    assert!(b.framing.align.is_open() && b.framing.align.models.is_empty());
    sync::apply(&mut b.h, Command::RemoveNode { node }, None).unwrap();
    b.frame(vec![]);
    assert!(!b.framing.align.is_open());
}

#[test]
fn the_size_of_the_node_is_that_of_the_project() {
    let b = Bench::new(None);
    let [w, h] = b.h.graph().resolution();
    let param = |name: &str| b.h.graph().node(b.node()).unwrap().params.get(name).cloned();
    assert_eq!((param("width"), param("height")), (Some(ParamValue::Int(w as i32)), Some(ParamValue::Int(h as i32))));
}
