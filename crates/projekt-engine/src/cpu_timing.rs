//! CPU cost of the evaluation, measured permanently: one `Instant` per recomputed node and one
//! around each evaluation, kept over a sliding window. No environment variable, no GPU wait.

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use projekt_graph::NodeId;

/// Number of frames of the sliding windows (2 seconds at 60 fps).
pub const CPU_WINDOW: usize = 120;

/// Average and maximum of a duration over a window.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TimeStats {
    pub avg: Duration,
    pub max: Duration,
}

/// Sliding window of durations (the last [`CPU_WINDOW`] ones).
#[derive(Debug, Default)]
pub struct RollingTimes(VecDeque<Duration>);

impl RollingTimes {
    pub fn push(&mut self, d: Duration) {
        if self.0.len() == CPU_WINDOW {
            self.0.pop_front();
        }
        self.0.push_back(d);
    }

    /// Number of samples in the window.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `None` as long as nothing has been pushed.
    pub fn stats(&self) -> Option<TimeStats> {
        let max = self.0.iter().copied().max()?;
        Some(TimeStats { avg: self.0.iter().sum::<Duration>() / self.0.len() as u32, max })
    }
}

/// CPU cost of a node over the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeCpu {
    pub node: NodeId,
    /// Average per frame of the window (a frame that reuses the node counts as zero), and the
    /// longest recomputation.
    pub times: TimeStats,
    /// Number of frames of the window that recomputed the node.
    pub recomputed: usize,
}

/// CPU costs of the last frames.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CpuCosts {
    /// Number of frames of the window.
    pub frames: usize,
    /// Whole evaluation of a frame (`None` before the first one).
    pub evaluation: Option<TimeStats>,
    /// Nodes recomputed during the window, from the most to the least expensive.
    pub nodes: Vec<NodeCpu>,
}

/// Recomputations of one frame.
pub(crate) type FrameNodes = Vec<(NodeId, Duration)>;

#[derive(Default)]
pub(crate) struct CpuHistory {
    totals: RollingTimes,
    nodes: VecDeque<FrameNodes>,
}

impl CpuHistory {
    /// An empty list for the next frame, reusing the allocation of the frame that leaves the window.
    pub(crate) fn frame_list(&mut self) -> FrameNodes {
        let mut v = if self.nodes.len() == CPU_WINDOW { self.nodes.pop_front().unwrap_or_default() } else { Vec::new() };
        v.clear();
        v
    }

    pub(crate) fn record(&mut self, total: Duration, nodes: FrameNodes) {
        self.totals.push(total);
        if self.nodes.len() == CPU_WINDOW {
            self.nodes.pop_front();
        }
        self.nodes.push_back(nodes);
    }

    pub(crate) fn costs(&self) -> CpuCosts {
        // Sum, maximum and count of each node.
        let mut sums: BTreeMap<NodeId, (Duration, Duration, usize)> = BTreeMap::new();
        for &(id, d) in self.nodes.iter().flatten() {
            let s = sums.entry(id).or_default();
            s.0 += d;
            s.1 = s.1.max(d);
            s.2 += 1;
        }
        let frames = self.totals.len();
        let mut nodes: Vec<NodeCpu> = sums
            .into_iter()
            .map(|(node, (sum, max, recomputed))| NodeCpu { node, times: TimeStats { avg: sum / frames.max(1) as u32, max }, recomputed })
            .collect();
        nodes.sort_by(|a, b| b.times.avg.cmp(&a.times.avg).then(a.node.cmp(&b.node)));
        CpuCosts { frames, evaluation: self.totals.stats(), nodes }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn node_average_counts_the_reused_frames() {
        let mut h = CpuHistory::default();
        h.record(ms(5), vec![(NodeId(1), ms(4)), (NodeId(2), ms(1))]);
        h.record(ms(3), vec![(NodeId(2), ms(3))]);
        let c = h.costs();
        assert_eq!(c.frames, 2);
        assert_eq!(c.evaluation, Some(TimeStats { avg: ms(4), max: ms(5) }));
        assert_eq!(c.nodes[0], NodeCpu { node: NodeId(1), times: TimeStats { avg: ms(2), max: ms(4) }, recomputed: 1 });
        assert_eq!(c.nodes[1], NodeCpu { node: NodeId(2), times: TimeStats { avg: ms(2), max: ms(3) }, recomputed: 2 });
    }

    #[test]
    fn old_frames_leave_the_window() {
        let mut h = CpuHistory::default();
        h.record(ms(900), vec![(NodeId(1), ms(900))]);
        for _ in 0..CPU_WINDOW {
            let list = h.frame_list();
            h.record(ms(1), list);
        }
        let c = h.costs();
        assert_eq!(c.frames, CPU_WINDOW);
        assert_eq!(c.evaluation.map(|s| s.max), Some(ms(1)));
        assert!(c.nodes.is_empty());
    }
}
