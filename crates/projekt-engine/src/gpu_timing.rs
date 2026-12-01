//! Measures the real GPU time per frame and per node (wgpu timestamp queries).
//!
//! Each evaluated frame writes a timestamp marker before the first node and then after each
//! recomputed node; the GPU duration of a node is the gap between its two markers. The markers
//! go through the encoder's `write_timestamp` (`TIMESTAMP_QUERY_INSIDE_ENCODERS`) or, failing
//! that, through an empty compute pass that writes its start (`TIMESTAMP_QUERY` alone). With
//! neither of the two, the measurement is simply absent (see `Engine::gpu_timing_available`).
//!
//! Reading never blocks: the results of a frame are copied into one of the buffers of a
//! ring, then read back once the GPU has finished (at least one or two frames later). The UI
//! thread only does a `poll` without waiting.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use projekt_graph::NodeId;

/// Number of readback buffers in flight: the frame read is at most this far behind.
const RING: usize = 3;
/// Maximum markers per frame (one for the start, one per recomputed node).
const MAX_MARKERS: u32 = 512;

/// wgpu features to request when creating the device, among those of the adapter.
pub fn timing_features(available: wgpu::Features) -> wgpu::Features {
    (wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS) & available
}

/// Measurements read for a frame.
#[derive(Debug, Clone, Default)]
pub struct FrameTimings {
    /// GPU time of the nodes recomputed during this frame.
    pub nodes: BTreeMap<NodeId, Duration>,
    /// GPU time of the whole frame (from the first to the last marker). Zero when no node was
    /// recomputed: it must then not be mistaken for the cost of the frame.
    pub total: Duration,
    /// True for the measurement of the previews reduction (separate encoder, only `total` is filled).
    pub previews: bool,
}

struct Slot {
    readback: wgpu::Buffer,
    /// Nodes measured by this frame (in marker order), or `None` if free.
    nodes: Option<Vec<NodeId>>,
    /// True if this frame measures the previews reduction (a single interval, no node).
    previews: bool,
    ready: Arc<AtomicBool>,
    /// True if `map_async` failed: the buffer is then freed at the next readback.
    failure: Arc<AtomicBool>,
}

/// Frame being encoded.
pub struct TimedFrame {
    buffer: usize,
    nodes: Vec<NodeId>,
    previews: bool,
}

impl TimedFrame {
    /// Number of markers written: one for the start, one per node, or a single end one for the previews.
    fn markers(&self) -> usize {
        markers(self.nodes.len(), self.previews)
    }
}

fn markers(nodes: usize, previews: bool) -> usize {
    if previews { 2 } else { nodes + 1 }
}

pub struct GpuTimer {
    query_set: wgpu::QuerySet,
    resolution: wgpu::Buffer,
    buffers: Vec<Slot>,
    period_ns: f32,
    in_encoder: bool,
    next: usize,
    /// Failed readbacks since creation (each failure frees its buffer).
    failures: u32,
}

impl GpuTimer {
    /// `None` if the device lacks `TIMESTAMP_QUERY`.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        let f = device.features();
        if !f.contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let size = u64::from(MAX_MARKERS) * wgpu::QUERY_SIZE as u64;
        let query_set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("projekt.timing"),
            ty: wgpu::QueryType::Timestamp,
            count: MAX_MARKERS,
        });
        let resolution = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("projekt.timing.resolve"),
            size: size,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let buffers = (0..RING)
            .map(|_| Slot {
                readback: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("projekt.timing.readback"),
                    size: size,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                nodes: None,
                previews: false,
                ready: Arc::new(AtomicBool::new(false)),
                failure: Arc::new(AtomicBool::new(false)),
            })
            .collect();
        Some(Self {
            query_set,
            resolution,
            buffers,
            period_ns: queue.get_timestamp_period(),
            in_encoder: f.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS),
            next: 0,
            failures: 0,
        })
    }

    /// Measurement mode, for display. In the fallback mode (`uses_passes`), each marker is an
    /// empty compute pass: the durations then include the cost of the marker passes.
    pub fn mode(&self) -> String {
        if self.in_encoder {
            projekt_i18n::t!("engine.gpu_timing.encoder_mode")
        } else {
            projekt_i18n::t!("engine.gpu_timing.pass_mode")
        }
    }

    /// True in the fallback mode where each marker is an empty compute pass.
    pub fn uses_passes(&self) -> bool {
        !self.in_encoder
    }

    /// Number of failed readbacks (measurement continues on the freed buffers).
    pub fn failures(&self) -> u32 {
        self.failures
    }

    fn mark(&self, encoder: &mut wgpu::CommandEncoder, index: u32) {
        if self.in_encoder {
            encoder.write_timestamp(&self.query_set, index);
        } else {
            let _ = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("projekt.timing.marker"),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                    query_set: &self.query_set,
                    beginning_of_pass_write_index: Some(index),
                    end_of_pass_write_index: None,
                }),
            });
        }
    }

    /// Starts measuring a frame: `None` if all the buffers are still in flight (the frame
    /// is then not measured, without blocking anything).
    pub fn begin(&mut self, encoder: &mut wgpu::CommandEncoder) -> Option<TimedFrame> {
        self.begin_kind(encoder, false)
    }

    /// Starts measuring the previews reduction (separate encoder); ends with
    /// [`GpuTimer::end_previews`] then [`GpuTimer::finish`].
    pub fn begin_previews(&mut self, encoder: &mut wgpu::CommandEncoder) -> Option<TimedFrame> {
        self.begin_kind(encoder, true)
    }

    /// Writes the end marker of the previews reduction.
    pub fn end_previews(&self, image: &TimedFrame, encoder: &mut wgpu::CommandEncoder) {
        self.mark(encoder, 1);
        debug_assert!(image.previews);
    }

    fn begin_kind(&mut self, encoder: &mut wgpu::CommandEncoder, previews: bool) -> Option<TimedFrame> {
        let buffer = (0..RING).map(|i| (self.next + i) % RING).find(|&i| self.buffers[i].nodes.is_none())?;
        self.next = (buffer + 1) % RING;
        self.mark(encoder, 0);
        Some(TimedFrame { buffer, nodes: Vec::new(), previews })
    }

    /// Writes the end marker of a recomputed node.
    pub fn node_finished(&self, image: &mut TimedFrame, encoder: &mut wgpu::CommandEncoder, node: NodeId) {
        let index = image.nodes.len() as u32 + 1;
        if index >= MAX_MARKERS {
            return;
        }
        self.mark(encoder, index);
        image.nodes.push(node);
    }

    /// Ends the encoding: resolves the queries into the readback buffer. To call
    /// before `finish()`, then [`GpuTimer::after_submission`] after `submit`.
    pub fn finish(&mut self, image: &TimedFrame, encoder: &mut wgpu::CommandEncoder) {
        let n = image.markers() as u32;
        encoder.resolve_query_set(&self.query_set, 0..n, &self.resolution, 0);
        encoder.copy_buffer_to_buffer(
            &self.resolution,
            0,
            &self.buffers[image.buffer].readback,
            0,
            u64::from(n) * wgpu::QUERY_SIZE as u64,
        );
    }

    /// Requests the asynchronous readback of the buffer (after the encoder is submitted).
    pub fn after_submission(&mut self, image: TimedFrame) {
        let t = &mut self.buffers[image.buffer];
        let n = image.markers() as u64;
        t.previews = image.previews;
        t.nodes = Some(image.nodes);
        t.ready.store(false, Ordering::Release);
        t.failure.store(false, Ordering::Release);
        let (ready, failure) = (t.ready.clone(), t.failure.clone());
        t.readback.slice(0..n * wgpu::QUERY_SIZE as u64).map_async(wgpu::MapMode::Read, move |r| {
            if r.is_ok() {
                ready.store(true, Ordering::Release);
            } else {
                failure.store(true, Ordering::Release);
            }
        });
    }

    /// Reads back, without waiting, the frames the GPU has finished: returns the most recent of each
    /// kind (nodes, then previews), if any.
    pub fn collect(&mut self, device: &wgpu::Device) -> Vec<FrameTimings> {
        let _ = device.poll(wgpu::PollType::Poll);
        let mut latest: Vec<(u64, FrameTimings)> = Vec::new();
        for t in &mut self.buffers {
            if t.nodes.is_some() && t.failure.swap(false, Ordering::AcqRel) {
                // Failed readback: the buffer is not mapped, free it for the following frames.
                t.nodes = None;
                t.ready.store(false, Ordering::Release);
                self.failures += 1;
                continue;
            }
            if t.nodes.is_none() || !t.ready.load(Ordering::Acquire) {
                continue;
            }
            let nodes = t.nodes.take().unwrap_or_default();
            let n = markers(nodes.len(), t.previews);
            let time: Vec<u64> = {
                match t.readback.slice(0..(n * wgpu::QUERY_SIZE as usize) as u64).get_mapped_range() {
                    Ok(view) => view.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().expect("8 bytes"))).collect(),
                    Err(_) => Vec::new(),
                }
            };
            t.readback.unmap();
            t.ready.store(false, Ordering::Release);
            if let Some(m) = interpret(&nodes, t.previews, &time, self.period_ns) {
                keep_latest(&mut latest, time[n - 1], m);
            }
        }
        latest.sort_by_key(|(_, m)| m.previews);
        latest.into_iter().map(|(_, m)| m).collect()
    }
}

/// Converts the markers read into durations; `None` if the readback is incomplete.
fn interpret(nodes: &[NodeId], previews: bool, time: &[u64], period_ns: f32) -> Option<FrameTimings> {
    let n = markers(nodes.len(), previews);
    if time.len() < n {
        return None;
    }
    let to_duration = |a: u64, b: u64| Duration::from_nanos((b.saturating_sub(a) as f64 * f64::from(period_ns)) as u64);
    let mut m = FrameTimings { previews, ..Default::default() };
    if !previews {
        for (i, id) in nodes.iter().enumerate() {
            m.nodes.insert(*id, to_duration(time[i], time[i + 1]));
        }
    }
    m.total = to_duration(time[0], time[n - 1]);
    Some(m)
}

/// Keeps, for each kind of frame, the one whose last marker is the latest.
fn keep_latest(latest: &mut Vec<(u64, FrameTimings)>, end: u64, m: FrameTimings) {
    match latest.iter_mut().find(|(_, d)| d.previews == m.previews) {
        Some(d) if end >= d.0 => *d = (end, m),
        Some(_) => {}
        None => latest.push((end, m)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: f32 = 1_000_000.0;

    #[test]
    fn node_durations_are_the_gaps_between_markers() {
        let nodes = [NodeId(4), NodeId(9)];
        let m = interpret(&nodes, false, &[100, 300, 700], 2.0).expect("complete");
        assert_eq!(m.nodes[&NodeId(4)], Duration::from_nanos(400));
        assert_eq!(m.nodes[&NodeId(9)], Duration::from_nanos(800));
        assert_eq!(m.total, Duration::from_nanos(1200));
        assert!(!m.previews);
    }

    #[test]
    fn a_frame_without_recomputed_node_has_a_zero_total() {
        let m = interpret(&[], false, &[500], 1.0).expect("one marker");
        assert!(m.nodes.is_empty());
        assert_eq!(m.total, Duration::ZERO);
    }

    #[test]
    fn an_incomplete_readback_is_ignored() {
        assert!(interpret(&[NodeId(1), NodeId(2)], false, &[1, 2], 1.0).is_none());
        assert!(interpret(&[], true, &[1], 1.0).is_none());
    }

    #[test]
    fn previews_have_a_single_interval_and_no_node() {
        let m = interpret(&[], true, &[10, 10 + 3 * MS as u64], 1.0).expect("complete");
        assert!(m.previews && m.nodes.is_empty());
        assert_eq!(m.total, Duration::from_millis(3));
    }

    #[test]
    fn a_counter_that_goes_backwards_gives_a_zero_duration() {
        let m = interpret(&[NodeId(1)], false, &[900, 100], 1.0).expect("complete");
        assert_eq!(m.total, Duration::ZERO);
    }

    #[test]
    fn the_most_recent_of_each_kind_wins() {
        let image = |ms: u64, previews: bool| FrameTimings { total: Duration::from_millis(ms), previews, ..Default::default() };
        let mut d = Vec::new();
        keep_latest(&mut d, 50, image(1, false));
        keep_latest(&mut d, 80, image(2, false));
        keep_latest(&mut d, 60, image(3, false));
        keep_latest(&mut d, 10, image(7, true));
        assert_eq!(d.len(), 2);
        assert_eq!(d.iter().find(|(_, m)| !m.previews).map(|(_, m)| m.total), Some(Duration::from_millis(2)));
        assert_eq!(d.iter().find(|(_, m)| m.previews).map(|(_, m)| m.total), Some(Duration::from_millis(7)));
    }
}
