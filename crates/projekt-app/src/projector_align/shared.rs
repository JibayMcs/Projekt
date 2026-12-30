//! What the window of the model and the crosses on the output say to each other: the points
//! selected, the state of the alignment, the lines of the model. Kept in the memory of egui, since
//! the two are drawn by different parts of the application (and in different windows).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use projekt_graph::projector_solve::AlignPoint;
use projekt_graph::{Graph, NodeId};

use super::points;
use super::scene::Wire;
use super::status::{Solver, Status};

/// The crosses not drawn for this long are no longer on the output.
const GONE: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct State {
    /// Points selected in each node.
    selected: BTreeMap<NodeId, BTreeSet<usize>>,
    solvers: BTreeMap<NodeId, Solver>,
    /// Lines of the model of each node, in the space of its scene.
    pub wires: BTreeMap<NodeId, Arc<Wire>>,
    /// The wireframe is not drawn over the output.
    pub wire_off: bool,
    /// Node whose crosses are drawn, and when they were last.
    crosses: Option<(NodeId, Instant)>,
}

impl State {
    /// The points selected in `node`, among `count`.
    pub fn selected(&self, node: NodeId, count: usize) -> BTreeSet<usize> {
        self.selected.get(&node).into_iter().flatten().copied().filter(|i| *i < count).collect()
    }

    pub fn select(&mut self, node: NodeId, points: BTreeSet<usize>) {
        self.selected.insert(node, points);
    }

    pub fn status(&mut self, g: &Graph, node: NodeId, list: &[AlignPoint]) -> Status {
        self.solvers.entry(node).or_default().status(list, points::options(g, node))
    }

    pub fn is_solving(&self, node: NodeId) -> bool {
        self.solvers.get(&node).is_some_and(Solver::is_busy)
    }

    /// The crosses of `node` are drawn at `time`.
    pub fn crosses_drawn(&mut self, node: NodeId, time: Instant) {
        self.crosses = Some((node, time));
    }

    /// The node whose crosses are on the output at `time`.
    pub fn crosses(&self, time: Instant) -> Option<NodeId> {
        self.crosses.filter(|(_, t)| time.saturating_duration_since(*t) < GONE).map(|(n, _)| n)
    }
}

#[derive(Clone, Default)]
pub struct Shared(Arc<Mutex<State>>);

impl Shared {
    pub fn of(ctx: &egui::Context) -> Self {
        ctx.data_mut(|d| d.get_temp_mut_or_default::<Self>(egui::Id::unique("projector-align-shared")).clone())
    }

    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
