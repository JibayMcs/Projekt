//! Node preview modes, per-node pinning and animation pause.
//!
//! The engine only evaluates what someone needs. [`needs`] says, for a frame, which nodes to
//! evaluate: the outputs (the engine adds their dependencies), the viewer, the previews
//! animated by the mode, the pinned previews and the previews still empty (see [`FirstImages`],
//! which bounds how long a preview may stay empty). A preview that is not animated keeps its
//! last frame. When frozen, only the outputs, the pinned previews and the first images are
//! evaluated, and no thumbnail moves but the pinned ones. Pausing freezes the project time ([`Clock`]): time-based
//! nodes no longer change, the output stays displayed.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use projekt_engine::Engine;
use projekt_graph::{Graph, NodeId, PortType, registry};

/// Refresh period of the animated previews (30 fps). Projector outputs, and depending on the mode
/// the viewer, are computed every frame; the other previews only at this rate.
pub const PERIOD_PREVIEWS: Duration = Duration::from_millis(33);
/// Longest time a preview is computed continuously while waiting for its first image: a node
/// that never gets one (source that never answers) is then left alone until the graph changes.
const FIRST_IMAGE_PATIENCE: Duration = Duration::from_secs(10);

/// Preview mode of the editor nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewMode {
    /// All nodes are evaluated every frame, all thumbnails are animated.
    All,
    /// Only the outputs (and the viewer) are rendered continuously; thumbnails stay frozen.
    Output,
    /// A node thumbnail animates when the mouse hovers it or it is selected.
    #[default]
    Hover,
    /// Previews are frozen; only the outputs stay rendered (projector).
    Frozen,
}

impl PreviewMode {
    /// All modes, in toolbar order.
    pub const ALL: [PreviewMode; 4] = [PreviewMode::All, PreviewMode::Output, PreviewMode::Hover, PreviewMode::Frozen];

    /// Stable name (configuration, MCP tool, `PROJEKT_PREVIEW` variable).
    pub fn name(self) -> &'static str {
        match self {
            PreviewMode::All => "all",
            PreviewMode::Output => "output",
            PreviewMode::Hover => "hover",
            PreviewMode::Frozen => "frozen",
        }
    }

    /// Mode designated by its name (ignoring case and surrounding spaces).
    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|m| m.name() == name)
    }

    /// Mode names, for error messages.
    pub fn names() -> String {
        Self::ALL.iter().map(|m| m.name()).collect::<Vec<_>>().join(", ")
    }

    /// Toolbar label.
    pub fn label(self) -> &'static str {
        match self {
            PreviewMode::All => crate::theme::label_of("preview_mode.all.label"),
            PreviewMode::Output => crate::theme::label_of("preview_mode.output.label"),
            PreviewMode::Hover => crate::theme::label_of("preview_mode.hover.label"),
            PreviewMode::Frozen => crate::theme::label_of("preview_mode.frozen.label"),
        }
    }

    /// Explanation shown when hovering the button.
    pub fn description(self) -> &'static str {
        match self {
            PreviewMode::All => crate::theme::label_of("preview_mode.all.description"),
            PreviewMode::Output => crate::theme::label_of("preview_mode.output.description"),
            PreviewMode::Hover => crate::theme::label_of("preview_mode.hover.description"),
            PreviewMode::Frozen => crate::theme::label_of("preview_mode.frozen.description"),
        }
    }
}

/// Project time, pausable at will. Time does not count during the pause: on resume, it
/// restarts from where it stopped.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    start: Instant,
    /// Accumulated duration of the finished pauses.
    offset: Duration,
    /// Start of the current pause, if any.
    frozen_at: Option<Instant>,
}

impl Clock {
    pub fn new(now: Instant) -> Self {
        Self { start: now, offset: Duration::ZERO, frozen_at: None }
    }

    /// Project time, in seconds, at the instant `now`.
    pub fn time(&self, now: Instant) -> f32 {
        let end = self.frozen_at.unwrap_or(now);
        end.saturating_duration_since(self.start).saturating_sub(self.offset).as_secs_f32()
    }

    pub fn paused(&self) -> bool {
        self.frozen_at.is_some()
    }

    /// Pauses (`pause` true) or resumes (false). No effect if the state is already that one.
    pub fn set_paused(&mut self, pause: bool, now: Instant) {
        match (pause, self.frozen_at) {
            (true, None) => self.frozen_at = Some(now),
            (false, Some(pause_start)) => {
                self.offset += now.saturating_duration_since(pause_start);
                self.frozen_at = None;
            }
            _ => {}
        }
    }

    /// Toggles the pause; returns the new state (true: paused).
    pub fn toggle(&mut self, now: Instant) -> bool {
        let pause = !self.paused();
        self.set_paused(pause, now);
        pause
    }
}

/// Preview settings, shared with the MCP server.
#[derive(Debug, Clone, Copy)]
pub struct PreviewSettings {
    pub mode: PreviewMode,
    pub clock: Clock,
}

/// What is happening in the editor for the current frame, collected by the application.
pub struct Situation<'a> {
    pub mode: PreviewMode,
    /// All the project nodes.
    pub all: &'a [NodeId],
    /// `output.screen` nodes, at every level.
    pub outputs: &'a [NodeId],
    /// Previews visible in the editor (selection included).
    pub visible: &'a [NodeId],
    /// Visible nodes still waiting for their first image (see [`FirstImages`]).
    pub without_image: &'a [NodeId],
    /// Selected nodes; the last one feeds the viewer.
    pub selection: &'a [NodeId],
    /// Node hovered by the mouse in the editor.
    pub hover: Option<NodeId>,
    /// Previews pinned in real time.
    pub pinned: &'a BTreeSet<NodeId>,
}

/// Nodes to compute for the frame.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Needs {
    /// Computed every frame.
    pub continuous: BTreeSet<NodeId>,
    /// Animated previews: computed and refreshed at a limited rate (see `PERIOD_PREVIEWS`).
    /// period). Thumbnails outside this set stay frozen.
    pub animated: BTreeSet<NodeId>,
}

/// Nodes to evaluate for the frame, according to the mode and the interaction.
pub fn needs(s: &Situation) -> Needs {
    let outputs = s.outputs.iter().copied();
    let without_image = s.without_image.iter().copied();
    let pinned = s.pinned.iter().copied();
    let selection = s.selection.iter().copied();
    let (continuous, animated): (BTreeSet<NodeId>, BTreeSet<NodeId>) = match s.mode {
        PreviewMode::All => (s.all.iter().copied().collect(), s.visible.iter().copied().collect()),
        PreviewMode::Output => {
            let continuous = outputs.clone().chain(without_image.clone()).chain(selection.clone().last()).collect();
            let animated = outputs.chain(without_image).chain(pinned).collect();
            (continuous, animated)
        }
        PreviewMode::Hover => {
            let continuous = outputs.clone().chain(without_image.clone()).collect();
            let animated = outputs
                .chain(without_image)
                .chain(pinned)
                .chain(s.hover)
                .chain(selection)
                .collect();
            (continuous, animated)
        }
        PreviewMode::Frozen => {
            // The outputs are rendered, their thumbnails do not move.
            let continuous = outputs.chain(without_image.clone()).collect();
            let animated = without_image.chain(pinned).collect();
            (continuous, animated)
        }
    };
    Needs { continuous, animated }
}

/// True when the image of `node`, shown by the viewer, is no longer computed: the "Frozen" mode
/// leaves out the selection, only the outputs and the pinned previews go on (see [`needs`]). The
/// viewer says so, otherwise a still image would look like a stopped project.
pub fn viewer_frozen(mode: PreviewMode, node: NodeId, outputs: &[NodeId], pinned: &BTreeSet<NodeId>) -> bool {
    mode == PreviewMode::Frozen && !outputs.contains(&node) && !pinned.contains(&node)
}

/// Fingerprint of what the images of `graph` depend on: nodes, parameters, bindings, expressions, links and
/// resolution. Moving or resizing a node, renaming one that no expression cites, or editing a
/// comment, leaves it unchanged.
pub fn content_key(graph: &Graph) -> u64 {
    let mut h = DefaultHasher::new();
    graph.resolution().hash(&mut h);
    for n in graph.nodes() {
        (n.id, &n.kind, graph.params_hash(n.id)).hash(&mut h);
        if !n.bindings.is_empty() {
            format!("{:?}", n.bindings).hash(&mut h);
        }
        for (key, e) in &n.expressions {
            (key, &e.text, &e.sources).hash(&mut h);
        }
    }
    for l in graph.links() {
        (&l.from, &l.to).hash(&mut h);
    }
    h.finish()
}

/// The visible previews still waiting for their first image, computed until they have it.
///
/// A preview has its first image once its node has been computed and no node it reads still
/// waits for external data (see `Operator::ready`: first frame of a video). From then on it is
/// not computed for its preview again before the graph changes, whatever it produced: a node
/// that never gives an image (nothing to relay) is computed once. The wait is bounded by
/// [`FIRST_IMAGE_PATIENCE`].
#[derive(Debug, Default)]
pub struct FirstImages {
    /// [`content_key`] the two lists below belong to.
    content: u64,
    /// Nodes that have their first image.
    done: HashSet<NodeId>,
    /// Since when each other node has been waiting.
    since: HashMap<NodeId, Instant>,
}

impl FirstImages {
    /// The nodes of `visible` to compute now. `content` is the [`content_key`] of `graph`.
    pub fn pending(&mut self, graph: &Graph, engine: &Engine, visible: &[NodeId], content: u64, now: Instant) -> Vec<NodeId> {
        // Flattened view: the merged output of a replicator is a node of it.
        let graph = graph.expanded();
        if content != self.content {
            *self = Self { content, ..Self::default() };
        }
        // A preview that left the view starts its wait over when it comes back.
        self.since.retain(|n, _| visible.contains(n));
        let mut waiting_for_data: Option<HashSet<NodeId>> = None;
        let mut pending = Vec::new();
        for &n in visible {
            let textured = graph
                .node(n)
                .and_then(|x| registry().get(&x.kind))
                .is_some_and(|k| k.outputs.iter().any(|p| p.type_ == PortType::Texture));
            if !textured {
                continue;
            }
            let computed = engine.evaluated(n);
            if computed && self.done.contains(&n) {
                continue;
            }
            // A node in error shows its error, not an image.
            let waits = engine.error(n).is_none()
                && (!computed || {
                    let data = waiting_for_data.get_or_insert_with(|| engine.awaiting_data().into_iter().collect());
                    !data.is_empty() && graph.evaluation_order(&[n]).is_ok_and(|up| up.iter().any(|u| data.contains(u)))
                });
            if !waits {
                self.since.remove(&n);
                self.done.insert(n);
            } else if now.saturating_duration_since(*self.since.entry(n).or_insert(now)) < FIRST_IMAGE_PATIENCE {
                pending.push(n);
            }
        }
        pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::{Binding, Command, History, ParamValue};

    fn id(n: u64) -> NodeId {
        NodeId(n)
    }

    /// Data of a test situation: nodes 1 and 2 are outputs, 3, 4 and 5 visible, 5 selected,
    /// 4 hovered, 6 out of view.
    struct Data {
        all: Vec<NodeId>,
        outputs: Vec<NodeId>,
        visible: Vec<NodeId>,
        without_image: Vec<NodeId>,
        selection: Vec<NodeId>,
        pinned: BTreeSet<NodeId>,
    }

    impl Data {
        fn standard(pinned: &[u64]) -> Self {
            Self {
                all: [1, 2, 3, 4, 5, 6].map(id).to_vec(),
                outputs: vec![id(1), id(2)],
                visible: vec![id(3), id(4), id(5)],
                without_image: vec![],
                selection: vec![id(5)],
                pinned: set(pinned),
            }
        }

        fn situation(&self, mode: PreviewMode) -> Situation<'_> {
            Situation {
                mode,
                all: &self.all,
                outputs: &self.outputs,
                visible: &self.visible,
                without_image: &self.without_image,
                selection: &self.selection,
                hover: Some(id(4)),
                pinned: &self.pinned,
            }
        }
    }

    fn set(v: &[u64]) -> BTreeSet<NodeId> {
        v.iter().map(|n| id(*n)).collect()
    }

    #[test]
    fn modes_are_read_by_name() {
        for m in PreviewMode::ALL {
            assert_eq!(PreviewMode::from_name(m.name()), Some(m));
        }
        assert_eq!(PreviewMode::from_name(" Hover "), Some(PreviewMode::Hover));
        assert_eq!(PreviewMode::from_name("fast"), None);
        assert_eq!(PreviewMode::default(), PreviewMode::Hover);
    }

    #[test]
    fn all_evaluates_everything_and_animates_the_visible() {
        let d = Data::standard(&[]);
        let b = needs(&d.situation(PreviewMode::All));
        assert_eq!(b.continuous, set(&[1, 2, 3, 4, 5, 6]));
        assert_eq!(b.animated, set(&[3, 4, 5]));
    }

    #[test]
    fn the_viewer_is_frozen_only_in_frozen_mode_off_the_outputs_and_pinned() {
        let outputs = [id(1)];
        for m in PreviewMode::ALL {
            assert_eq!(viewer_frozen(m, id(5), &outputs, &set(&[])), m == PreviewMode::Frozen, "{m:?}");
        }
        assert!(!viewer_frozen(PreviewMode::Frozen, id(1), &outputs, &set(&[])), "an output is always rendered");
        assert!(!viewer_frozen(PreviewMode::Frozen, id(5), &outputs, &set(&[5])), "a pinned preview goes on");
        let d = Data::standard(&[]);
        let b = needs(&d.situation(PreviewMode::Frozen));
        assert!(!b.continuous.contains(&id(5)) && !b.animated.contains(&id(5)), "consistent with needs");
    }

    #[test]
    fn output_only_computes_just_outputs_and_viewer() {
        let d = Data::standard(&[]);
        let b = needs(&d.situation(PreviewMode::Output));
        assert_eq!(b.continuous, set(&[1, 2, 5]), "outputs and viewer (last selected)");
        assert_eq!(b.animated, set(&[1, 2]), "thumbnails stay frozen except the outputs");
    }

    #[test]
    fn hover_animates_hovered_and_selected() {
        let d = Data::standard(&[]);
        let b = needs(&d.situation(PreviewMode::Hover));
        assert_eq!(b.continuous, set(&[1, 2]));
        assert_eq!(b.animated, set(&[1, 2, 4, 5]), "hovered and selected, not the other visible ones");
    }

    #[test]
    fn frozen_keeps_only_the_outputs() {
        let d = Data::standard(&[]);
        let b = needs(&d.situation(PreviewMode::Frozen));
        assert_eq!(b.continuous, set(&[1, 2]));
        assert!(b.animated.is_empty(), "no thumbnail moves, not even those of the outputs");
    }

    #[test]
    fn a_pinned_node_stays_animated_out_of_view() {
        let d = Data::standard(&[6]);
        for mode in [PreviewMode::Output, PreviewMode::Hover, PreviewMode::Frozen] {
            let b = needs(&d.situation(mode));
            assert!(b.animated.contains(&id(6)), "{mode:?}: the pinned node is animated");
            assert!(!b.continuous.contains(&id(6)), "{mode:?}: the pinned node is not computed every frame");
        }
    }

    #[test]
    fn an_empty_preview_is_computed_even_when_frozen() {
        let mut d = Data::standard(&[]);
        d.without_image = vec![id(3)];
        let b = needs(&d.situation(PreviewMode::Frozen));
        assert!(b.continuous.contains(&id(3)));
        assert!(b.animated.contains(&id(3)));
    }

    #[test]
    fn the_clock_does_not_count_the_pause() {
        let t0 = Instant::now();
        let mut h = Clock::new(t0);
        let s = Duration::from_secs;
        assert!((h.time(t0 + s(2)) - 2.0).abs() < 1e-3);
        h.set_paused(true, t0 + s(2));
        assert!(h.paused());
        assert!((h.time(t0 + s(10)) - 2.0).abs() < 1e-3, "frozen during the pause");
        h.set_paused(false, t0 + s(10));
        assert!((h.time(t0 + s(11)) - 3.0).abs() < 1e-3, "resumes where it stopped");
        assert!(h.toggle(t0 + s(11)));
        assert!(!h.toggle(t0 + s(12)));
    }

    /// Applies a command that creates a node and returns its id.
    fn add(h: &mut History, kind: &str) -> NodeId {
        h.apply(Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap()
    }

    fn connect(h: &mut History, from: NodeId, to: NodeId, port: &str) {
        h.apply(Command::Connect { from: (from, "output".into()), to: (to, port.into()) }).unwrap();
    }

    fn gpu() -> Option<Engine> {
        match Engine::new_headless() {
            Ok(mut engine) => {
                engine.set_resolution(64, 36);
                Some(engine)
            }
            Err(e) if std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") => {
                eprintln!("test skipped (PROJEKT_NO_GPU=1): {e}");
                None
            }
            Err(e) => panic!("no GPU ({e}); set PROJEKT_NO_GPU=1 to skip this test"),
        }
    }

    /// One frame of the editor in `mode`, every node on screen: what it computes.
    fn frame(engine: &mut Engine, first: &mut FirstImages, graph: &Graph, mode: PreviewMode, pinned: &BTreeSet<NodeId>, time: f32) -> BTreeSet<NodeId> {
        let all: Vec<NodeId> = graph.nodes().map(|n| n.id).collect();
        let outputs: Vec<NodeId> = graph.nodes().filter(|n| n.kind == "output.screen").map(|n| n.id).collect();
        let without_image = first.pending(graph, engine, &all, content_key(graph), Instant::now());
        let needs = needs(&Situation {
            mode,
            all: &all,
            outputs: &outputs,
            visible: &all,
            without_image: &without_image,
            selection: &[],
            hover: None,
            pinned,
        });
        let targets: Vec<NodeId> = needs.continuous.union(&needs.animated).copied().collect();
        engine.evaluate(graph, time, &targets).unwrap().recomputed.into_iter().collect()
    }

    #[test]
    fn frozen_recomputes_only_the_output_chain_and_the_pinned() {
        let Some(mut engine) = gpu() else { return };
        let mut h = History::new(Graph::new());
        // Output chain: an animated shader, composited over a static geometry render.
        let live = add(&mut h, "texture.shader");
        let code = "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(uv, fract(t), 1.0); }";
        h.apply(Command::SetParam { node: live, param: "code".into(), value: ParamValue::Text(code.into()) }).unwrap();
        let solid = add(&mut h, "geometry.cube");
        let render = add(&mut h, "texture.render3d");
        connect(&mut h, solid, render, "object1");
        let composite = add(&mut h, "texture.composite");
        connect(&mut h, render, composite, "bottom");
        connect(&mut h, live, composite, "top");
        let screen = add(&mut h, "output.screen");
        connect(&mut h, composite, screen, "input");
        // Dead branches: an animated shader, curves driving a colour, a geometry with its
        // turning preview, a relay that never has anything to show.
        let dead_shader = add(&mut h, "texture.shader");
        h.apply(Command::SetParam { node: dead_shader, param: "code".into(), value: ParamValue::Text(code.into()) }).unwrap();
        let curve = add(&mut h, "channels.keyframes");
        let keys = r#"[{"t":0.0,"v":0.0,"i":"linear"},{"t":60.0,"v":1.0,"i":"linear"}]"#;
        h.apply(Command::SetParam { node: curve, param: "keys".into(), value: ParamValue::Text(keys.into()) }).unwrap();
        let tinted = add(&mut h, "texture.color");
        h.apply(Command::BindParam { node: tinted, param: "color.r".into(), binding: Binding::new(curve, "value") }).unwrap();
        let dead_geometry = add(&mut h, "geometry.sphere");
        let empty = add(&mut h, "texture.switch");
        let graph = h.graph();

        let chain: BTreeSet<NodeId> = [live, solid, render, composite, screen].into_iter().collect();
        let mut first = FirstImages::default();
        let none = BTreeSet::new();
        let opening = frame(&mut engine, &mut first, graph, PreviewMode::Frozen, &none, 0.0);
        assert!(opening.contains(&dead_shader) && opening.contains(&tinted), "first images: {opening:?}");
        assert!(opening.contains(&dead_geometry), "its preview gets a first image too: {opening:?}");
        for k in 1..10 {
            let recomputed = frame(&mut engine, &mut first, graph, PreviewMode::Frozen, &none, k as f32 / 60.0);
            assert!(recomputed.is_subset(&chain), "frame {k}: {recomputed:?} outside {chain:?}");
            assert!(recomputed.contains(&live) && recomputed.contains(&composite), "frame {k}: {recomputed:?}");
            assert!(!recomputed.contains(&solid), "frame {k}: the preview of an upstream geometry is not redrawn");
        }
        assert!(first.pending(graph, &engine, &[empty], content_key(graph), Instant::now()).is_empty(), "computed once, image or not");

        let pinned: BTreeSet<NodeId> = [dead_shader].into_iter().collect();
        let recomputed = frame(&mut engine, &mut first, graph, PreviewMode::Frozen, &pinned, 1.0);
        assert!(recomputed.contains(&dead_shader), "a pinned preview is computed");
        assert!(!recomputed.contains(&tinted) && !recomputed.contains(&dead_geometry), "{recomputed:?}");

        // Moving a node is not a change of what is rendered; a parameter is.
        assert!(engine.up_to_date(h.graph(), tinted), "walked since the last change");
        let key = content_key(h.graph());
        h.apply(Command::MoveNode { node: live, position: [10.0, 20.0] }).unwrap();
        assert_eq!(content_key(h.graph()), key);
        h.apply(Command::SetParam { node: live, param: "code".into(), value: ParamValue::Text(String::new()) }).unwrap();
        assert_ne!(content_key(h.graph()), key);
        assert!(!engine.up_to_date(h.graph(), tinted), "the graph changed");
    }
}
