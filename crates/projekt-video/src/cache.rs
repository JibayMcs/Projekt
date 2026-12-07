//! Cache of decoded frames: a short round trip in a video (rewind then play again, short loop)
//! is served from memory instead of being decoded again.
//!
//! The frames stay in system memory (YUV, as the decoder returns them), never in GPU memory.
//! The cache is bounded in bytes and evicts the least recently used frame first.
//!
//! A cached frame can answer "the frame at position `t`" only if the cache knows that no other
//! frame of the file lies between its timestamp and `t`: each entry therefore keeps the
//! timestamp of the frame that follows it in the file, when it is known.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::VideoFrame;

/// Default budget of the cache of a player.
pub const DEFAULT_CACHE_BYTES: u64 = 256 << 20;

/// Tolerance on timestamp comparisons (seconds).
pub(crate) const EPS: f64 = 1e-3;

/// Bytes of system memory held by a frame.
pub fn frame_bytes(frame: &VideoFrame) -> u64 {
    let motion = frame.motion.as_ref().map_or(0, |m| m.vectors.len() * 4);
    (frame.data.len() + motion) as u64
}

/// Memory the system says it can still give, if it says so (Linux).
#[cfg(feature = "ffmpeg")]
pub(crate) fn available_memory() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = text.lines().find_map(|l| l.strip_prefix("MemAvailable:"))?;
    line.trim().trim_end_matches("kB").trim().parse::<u64>().ok().map(|kb| kb.saturating_mul(1024))
}

struct Entry {
    frame: Arc<VideoFrame>,
    /// Timestamp of the next frame of the file (infinite for the last one), if known.
    successor: Option<f64>,
    bytes: u64,
    stamp: u64,
}

/// A frame found in the cache.
pub struct Hit {
    pub frame: Arc<VideoFrame>,
    pub successor: Option<f64>,
}

/// Least recently used cache of frames, indexed by timestamp.
#[derive(Default)]
pub struct FrameCache {
    /// Entries by timestamp in microseconds.
    entries: BTreeMap<i64, Entry>,
    /// Use order: stamp to key.
    order: HashMap<u64, i64>,
    /// Smallest stamp that may still be in `order`.
    oldest: u64,
    stamp: u64,
    budget: u64,
    bytes: u64,
}

fn key(pts: f64) -> i64 {
    (pts * 1e6).round() as i64
}

impl FrameCache {
    pub fn new(budget: u64) -> Self {
        Self { budget, ..Self::default() }
    }

    /// Changes the budget (0 disables the cache) and evicts what no longer fits.
    pub fn set_budget(&mut self, budget: u64) {
        self.budget = budget;
        self.evict();
    }

    pub fn budget(&self) -> u64 {
        self.budget
    }

    /// Bytes of the frames held.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Number of frames held.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Keeps `frame` (ignored without a timestamp, or if it is larger than the budget).
    pub fn insert(&mut self, frame: &Arc<VideoFrame>, successor: Option<f64>) {
        let Some(pts) = frame.pts_seconds else { return };
        let bytes = frame_bytes(frame);
        if bytes > self.budget {
            return;
        }
        let k = key(pts);
        let successor = successor.or_else(|| self.entries.get(&k).and_then(|e| e.successor));
        self.remove(k);
        let stamp = self.next_stamp();
        self.order.insert(stamp, k);
        self.bytes += bytes;
        self.entries.insert(k, Entry { frame: frame.clone(), successor, bytes, stamp });
        self.evict();
    }

    /// Records that the frame at `pts` is followed by the one at `successor`.
    pub fn set_successor(&mut self, pts: f64, successor: f64) {
        if let Some(e) = self.entries.get_mut(&key(pts)) {
            e.successor = Some(successor);
        }
    }

    /// The frame to show at `position`: the one with the greatest timestamp lower than or equal
    /// to it, if the cache is sure of it. `first_pts`: timestamp of the first frame of the file,
    /// which also answers for the positions before it.
    pub fn lookup(&mut self, position: f64, first_pts: Option<f64>) -> Option<Hit> {
        let k = match first_pts {
            Some(first) if position < first => key(first),
            _ => {
                let (k, e) = self.entries.range(..=key(position + EPS)).next_back()?;
                if !covers(e.frame.pts_seconds?, e.successor, position, first_pts) {
                    return None;
                }
                *k
            }
        };
        let stamp = self.next_stamp();
        let e = self.entries.get_mut(&k)?;
        self.order.remove(&e.stamp);
        e.stamp = stamp;
        self.order.insert(stamp, k);
        Some(Hit { frame: e.frame.clone(), successor: e.successor })
    }

    fn next_stamp(&mut self) -> u64 {
        self.stamp += 1;
        self.stamp
    }

    fn remove(&mut self, k: i64) {
        if let Some(e) = self.entries.remove(&k) {
            self.order.remove(&e.stamp);
            self.bytes -= e.bytes;
        }
    }

    fn evict(&mut self) {
        while self.bytes > self.budget && self.oldest <= self.stamp {
            if let Some(k) = self.order.get(&self.oldest).copied() {
                self.remove(k);
            }
            self.oldest += 1;
        }
    }
}

/// True if a frame at `pts`, followed by `successor`, is the one to show at `position`.
pub(crate) fn covers(pts: f64, successor: Option<f64>, position: f64, first_pts: Option<f64>) -> bool {
    if position < pts - EPS {
        // Before the whole stream, the first frame is shown.
        return first_pts.is_some_and(|first| pts <= first + EPS);
    }
    match successor {
        Some(s) => position + EPS < s,
        None => position - pts <= EPS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FrameFormat, YuvMatrix};

    fn frame(pts: f64) -> Arc<VideoFrame> {
        Arc::new(VideoFrame {
            width: 4,
            height: 2,
            format: FrameFormat::Nv12,
            pts_seconds: Some(pts),
            full_range: false,
            data: vec![0; 100],
            uv_width: 2,
            uv_height: 1,
            unit: 256.0,
            motion: None,
            matrix: YuvMatrix::Bt709,
        })
    }

    fn pts(c: &mut FrameCache, position: f64) -> Option<f64> {
        c.lookup(position, Some(0.0)).and_then(|h| h.frame.pts_seconds)
    }

    #[test]
    fn a_frame_answers_only_up_to_its_successor() {
        let mut c = FrameCache::new(1000);
        c.insert(&frame(0.0), None);
        // Successor unknown: only its own instant.
        assert_eq!(pts(&mut c, 0.0), Some(0.0));
        assert_eq!(pts(&mut c, 0.05), None);
        c.set_successor(0.0, 0.1);
        assert_eq!(pts(&mut c, 0.05), Some(0.0));
        assert_eq!(pts(&mut c, 0.1), None);
        // The last frame answers for everything after it, the first for everything before.
        c.insert(&frame(0.1), Some(f64::INFINITY));
        assert_eq!(pts(&mut c, 5.0), Some(0.1));
        assert_eq!(pts(&mut c, -1.0), Some(0.0));
    }

    #[test]
    fn the_least_recently_used_frame_is_evicted() {
        let mut c = FrameCache::new(300);
        for i in 0..3 {
            c.insert(&frame(f64::from(i)), Some(f64::from(i + 1)));
        }
        assert_eq!((c.len(), c.bytes()), (3, 300));
        assert_eq!(pts(&mut c, 0.0), Some(0.0));
        c.insert(&frame(3.0), Some(4.0));
        assert_eq!((c.len(), c.bytes()), (3, 300));
        assert_eq!(pts(&mut c, 1.0), None);
        assert_eq!(pts(&mut c, 0.0), Some(0.0));
        c.set_budget(0);
        assert!(c.is_empty());
        c.insert(&frame(9.0), None);
        assert!(c.is_empty());
    }
}
