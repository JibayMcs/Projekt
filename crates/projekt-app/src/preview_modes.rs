//! Node preview modes, per-node pinning and animation pause.
//!
//! The engine only evaluates what someone needs. [`needs`] says, for a frame, which nodes to
//! evaluate: the outputs (the engine adds their dependencies), the viewer, the previews
//! animated by the mode, the pinned previews and the previews still empty. A preview that is
//! not animated keeps its last frame. Pausing freezes the project time ([`Clock`]): time-based
//! nodes no longer change, the output stays displayed.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use projekt_graph::NodeId;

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
            PreviewMode::All => "Tous en temps réel",
            PreviewMode::Output => "Sortie seule",
            PreviewMode::Hover => "Au survol",
            PreviewMode::Frozen => "Figés",
        }
    }

    /// Explanation shown when hovering the button.
    pub fn description(self) -> &'static str {
        match self {
            PreviewMode::All => "Tous les nœuds sont calculés et toutes les miniatures sont animées. Le plus coûteux.",
            PreviewMode::Output => {
                "Seules les sorties et la visionneuse sont calculées en continu. Les miniatures restent figées sur leur dernière image."
            }
            PreviewMode::Hover => "La miniature d'un nœud s'anime quand la souris le survole ou qu'il est sélectionné.",
            PreviewMode::Frozen => "Les miniatures sont figées. Seules les sorties sont calculées (projecteur).",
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
    /// Visible nodes that produce a texture but do not have one yet (first computation).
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
            let continuous = outputs.clone().chain(without_image.clone()).collect();
            let animated = outputs.chain(without_image).chain(pinned).collect();
            (continuous, animated)
        }
    };
    Needs { continuous, animated }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(b.animated, set(&[1, 2]));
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
}
