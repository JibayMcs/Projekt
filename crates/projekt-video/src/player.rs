//! Video player: decoding runs in a dedicated thread, never in the calling one.
//!
//! The thread opens the file (NVDEC, VAAPI, D3D11VA or software, see [`HwBackend`]), decodes
//! to NV12 (or to `Yuv16` for wide videos: 10 bits, 4:2:2, 4:4:4) and pushes the frames into a **bounded** queue: when it is full, the thread
//! waits. The caller only asks for "the frame at position `t`" with
//! [`Player::advance_to`]: it reads the queue without ever decoding itself.
//!
//! Two ways to use it:
//! - **free** (`wait = None`): takes what is already ready, never blocking. If the wanted frame
//!   is not there yet (opening, seek, slow decoder), the previous one stays and
//!   [`Player::is_settled`] is false: ask again later;
//! - **locked** (`wait = Some(delay)`): the call waits for the wanted frame, so the result
//!   depends only on `t` (same position, same frame), not on the speed of the machine.
//!
//! The wanted frame at position `t` is the one whose timestamp is the greatest among
//! those lower than or equal to `t` (the first frame if `t` precedes the whole stream).
//!
//! The decoded frames are kept in a bounded cache ([`FrameCache`]): a position already seen is
//! answered without the decoder. Otherwise the stream of the thread runs in one of two
//! directions:
//! - **forward**: frame after frame; a large jump forwards or a cut backwards triggers a `seek`;
//! - **backward** (positions that go down, or [`Player::set_reverse`]): the thread decodes by
//!   blocks (seek to the previous key frame, decode forward into a buffer) and delivers each
//!   block from its last frame to its first, preparing the next block meanwhile. No seek per
//!   frame.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError, channel, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::cache::{DEFAULT_CACHE_BYTES, EPS, FrameCache, available_memory, covers, frame_bytes};
use crate::decoder::{DecoderOptions, StreamInfo, VideoDecoder};
use crate::{FrameFormat, HwBackend, VideoError, VideoFrame};

/// At most this many frames decoded in advance (size of the bounded queue).
pub const QUEUE_CAPACITY: usize = 6;
/// Beyond this gap in the direction of the stream, we seek rather than decode everything.
const JUMP_THRESHOLD: f64 = 2.0;
/// Start position beyond which we seek instead of decoding from the beginning.
const OFFSET_START: f64 = 0.5;
/// A larger step backwards in one call is a cut, not a reverse playback.
const REVERSE_STEP: f64 = 1.0;
/// Memory of the reverse playback buffers, whatever the budget of the cache.
const MIN_REVERSE_BYTES: u64 = 128 << 20;
/// Bounds of the number of frames of a reverse block.
const BLOCK_FRAMES: (u64, u64) = (4, 120);

#[derive(Clone, Copy)]
struct Seek {
    generation: u64,
    position: f64,
    reverse: bool,
}

enum Message {
    Opened(Box<StreamInfo>),
    /// `lap`: loop lap number of the thread (0 at the start, +1 each time it restarts from the
    /// other end). `successor`: timestamp of the next frame of the file, known in reverse.
    Image { generation: u64, lap: u32, successor: Option<f64>, image: Box<VideoFrame> },
    End { generation: u64 },
    Error(String),
}

/// State shared between the player and its thread.
#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    /// Playback is looping: the thread restarts on its own from the other end of the file.
    looping: AtomicBool,
    /// Bytes the reverse playback buffers may hold.
    reverse_bytes: AtomicU64,
    /// Seeks done by the decoder (requested ones and those of the reverse blocks).
    decoder_seeks: AtomicU32,
}

struct Queued {
    frame: Arc<VideoFrame>,
    lap: u32,
    successor: Option<f64>,
}

/// Player of a video file, caller side (see the module).
pub struct Player {
    commands: Sender<Seek>,
    messages: Receiver<Message>,
    shared: Arc<Shared>,
    looping_active: bool,
    thread: Option<JoinHandle<()>>,
    generation: u64,
    info: Option<StreamInfo>,
    error: Option<String>,
    current: Option<Arc<VideoFrame>>,
    /// Timestamp of the frame that follows `current` in the file, if known.
    current_successor: Option<f64>,
    /// Frame received from the stream, not yet consumed.
    next: Option<Queued>,
    /// Timestamp and lap of the last frame consumed from the stream since the last seek.
    consumed: Option<(f64, u32)>,
    /// Timestamp and lap of the last frame received since the last seek.
    received: Option<(f64, u32)>,
    cache: FrameCache,
    cache_requested: u64,
    /// Direction of the stream of the thread.
    stream_reverse: bool,
    /// Direction asked for by the caller ([`Player::set_reverse`]).
    reverse_hint: bool,
    /// The last move of the position went down (`None`: it has not moved yet).
    backward: Option<bool>,
    last_position: Option<f64>,
    /// Position of the last seek (`None`: stream of the opening).
    seek_position: Option<f64>,
    /// The stream is finished for the current generation.
    finished: bool,
    /// A seek is requested and its first frame has not arrived yet.
    seek_pending: bool,
    /// Timestamp of the first frame of the file (a backward seek would not go earlier).
    first_pts: Option<f64>,
    /// Frames decoded since opening (to measure the decoding rate).
    decoded: u64,
    /// Seeks requested since opening.
    seeks: u32,
    cache_hits: u64,
    /// The last [`Player::advance_to`] ended on the wanted frame.
    settled: bool,
}

impl Player {
    /// Starts the thread, which opens `path` with the requested accelerator (software fallback allowed).
    /// Returns immediately: opening (up to several hundred ms with
    /// NVDEC) happens in the thread.
    pub fn open(path: PathBuf, hw: HwBackend) -> Player {
        Self::open_with(path, hw, false)
    }

    /// Like [`open`](Self::open), with the export of motion vectors if `motion`
    /// (software decoding forced, see [`VideoFrame::motion`]).
    pub fn open_with(path: PathBuf, hw: HwBackend, motion: bool) -> Player {
        let (cmd_tx, cmd_rx) = channel();
        let (msg_tx, msg_rx) = sync_channel(QUEUE_CAPACITY);
        let shared = Arc::new(Shared::default());
        let worker_shared = shared.clone();
        let thread = std::thread::Builder::new()
            .name("projekt-video".into())
            .spawn(move || worker(path, hw, motion, cmd_rx, msg_tx, worker_shared))
            .ok();
        let mut player = Player {
            commands: cmd_tx,
            messages: msg_rx,
            shared,
            looping_active: false,
            thread,
            generation: 0,
            info: None,
            error: None,
            current: None,
            current_successor: None,
            next: None,
            consumed: None,
            received: None,
            cache: FrameCache::new(0),
            cache_requested: u64::MAX,
            stream_reverse: false,
            reverse_hint: false,
            backward: None,
            last_position: None,
            seek_position: None,
            finished: false,
            seek_pending: false,
            first_pts: None,
            decoded: 0,
            seeks: 0,
            cache_hits: 0,
            settled: false,
        };
        player.set_cache_budget(DEFAULT_CACHE_BYTES);
        player
    }

    /// Description of the stream, once the file is open.
    pub fn info(&self) -> Option<&StreamInfo> {
        self.info.as_ref()
    }

    /// Error message (opening or decoding impossible).
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// True as long as the file is neither open nor in error.
    pub fn is_opening(&self) -> bool {
        self.info.is_none() && self.error.is_none()
    }

    /// True if the current frame is the wanted one of the last [`advance_to`](Self::advance_to).
    /// False while the decoder has not delivered it (only without waiting, or after the delay).
    pub fn is_settled(&self) -> bool {
        self.settled
    }

    /// Duration of the stream in seconds (0 while unknown).
    pub fn duration(&self) -> f64 {
        self.info.as_ref().map_or(0.0, |i| i.duration)
    }

    /// Image actuellement choisie.
    pub fn current(&self) -> Option<&VideoFrame> {
        self.current.as_deref()
    }

    /// Number of frames decoded (and received in the queue) since opening.
    pub fn decoded(&self) -> u64 {
        self.decoded
    }

    /// Positions answered by the cache since opening.
    pub fn cache_hits(&self) -> u64 {
        self.cache_hits
    }

    /// The cache of decoded frames.
    pub fn cache(&self) -> &FrameCache {
        &self.cache
    }

    /// Memory budget of the cache of decoded frames, in bytes (0 disables it). Never more than
    /// half of the memory available when it is set. The reverse playback buffers take the same
    /// amount (at least 128 MB) while playing backwards.
    pub fn set_cache_budget(&mut self, bytes: u64) {
        if bytes == self.cache_requested {
            return;
        }
        self.cache_requested = bytes;
        let ceiling = available_memory().map_or(u64::MAX, |a| a / 2);
        self.cache.set_budget(bytes.min(ceiling));
        self.shared.reverse_bytes.store(bytes.max(MIN_REVERSE_BYTES).min(ceiling), Ordering::Relaxed);
    }

    /// Announces that playback goes backwards (negative speed): a seek then starts a reverse
    /// stream right away. Positions that go down are also detected without it.
    pub fn set_reverse(&mut self, reverse: bool) {
        self.reverse_hint = reverse;
    }

    /// Turns looping on or off. When looping, the decoding thread restarts from the other end of
    /// the file without waiting for the caller: the first frames of the next lap are already in
    /// the queue when the position gets there, so no stutter (no `seek` at that moment).
    pub fn set_looping(&mut self, looping: bool) {
        if looping == self.looping_active {
            return;
        }
        self.looping_active = looping;
        self.shared.looping.store(looping, Ordering::Relaxed);
        // The stream had already stopped at the end: restart it (otherwise the loop would not happen).
        if looping && self.finished && self.error.is_none() {
            let position = if self.stream_reverse { self.duration() } else { 0.0 };
            self.request_seek(position, self.stream_reverse);
        }
    }

    /// Number of seeks requested from the decoder since opening: continuous playback,
    /// boucle comprise, n'en demande aucun.
    pub fn seeks(&self) -> u32 {
        self.seeks
    }

    /// Seeks done by the decoder since opening: the requested ones, with one more for each block
    /// of reverse playback.
    pub fn decoder_seeks(&self) -> u32 {
        self.shared.decoder_seeks.load(Ordering::Relaxed)
    }

    fn handle_message(&mut self, m: Message) {
        match m {
            Message::Opened(i) => self.info = Some(*i),
            Message::Error(e) => self.error = Some(e),
            Message::End { generation } if generation == self.generation => {
                self.finished = true;
                self.seek_pending = false;
                if let Some((pts, _)) = self.received {
                    if self.stream_reverse {
                        // Nothing before the last frame received: it is the first of the file.
                        self.first_pts = Some(pts);
                    } else {
                        self.link(pts, f64::INFINITY);
                    }
                }
            }
            Message::Image { generation, lap, successor, image } if generation == self.generation => {
                self.decoded += 1;
                let first_of_seek = self.seek_pending;
                self.seek_pending = false;
                let frame: Arc<VideoFrame> = Arc::from(image);
                if let Some(pts) = frame.pts_seconds {
                    // First frame of the file: the first one of the opening, or the one a seek to
                    // the start lands on although it is later than the position.
                    let starts_late = first_of_seek && !self.stream_reverse && self.seek_position.is_some_and(|s| s <= OFFSET_START && pts > s + EPS);
                    if (self.first_pts.is_none() && generation == 0) || starts_late {
                        self.first_pts = Some(pts);
                    }
                    if let Some((before, before_lap)) = self.received {
                        match (self.stream_reverse, before_lap == lap) {
                            (false, true) => self.link(before, pts),
                            (false, false) => self.link(before, f64::INFINITY),
                            (true, false) => self.first_pts = Some(before),
                            (true, true) => {}
                        }
                    }
                    self.received = Some((pts, lap));
                }
                self.cache.insert(&frame, successor);
                self.next = Some(Queued { frame, lap, successor });
            }
            // Frame or end of a stale generation (before a seek): ignored.
            Message::Image { .. } | Message::End { .. } => {}
        }
    }

    /// Records that the frame at `pts` is followed by the one at `successor`.
    fn link(&mut self, pts: f64, successor: f64) {
        self.cache.set_successor(pts, successor);
        if self.current.as_ref().and_then(|f| f.pts_seconds) == Some(pts) {
            self.current_successor = Some(successor);
        }
    }

    fn request_seek(&mut self, position: f64, reverse: bool) {
        self.generation += 1;
        self.seeks += 1;
        self.next = None;
        self.consumed = None;
        self.received = None;
        self.finished = false;
        self.seek_pending = true;
        self.seek_position = Some(position);
        self.stream_reverse = reverse;
        let _ = self.commands.send(Seek { generation: self.generation, position, reverse });
    }

    /// The position went from the end to the start of a loop: far behind the last frame
    /// consumed, so the short way to it goes through the end of the file.
    fn wraps_forward(&self, position: f64, consumed: f64) -> bool {
        let d = self.duration();
        self.looping_active && self.backward != Some(true) && !self.finished && d > 0.0 && consumed - position > d / 2.0 && consumed >= d - JUMP_THRESHOLD && position < JUMP_THRESHOLD
    }

    /// The position went from the start to the end of a loop (backwards).
    fn wraps_backward(&self, position: f64, consumed: f64) -> bool {
        let d = self.duration();
        self.looping_active && self.backward.unwrap_or(self.reverse_hint) && d > 0.0 && position - consumed > d / 2.0 && consumed < JUMP_THRESHOLD && position >= d - JUMP_THRESHOLD
    }

    /// True if the stream, as it is, leads to the frame at `position`.
    fn reachable(&self, position: f64) -> bool {
        let consumed = self.consumed.map(|c| c.0);
        let next = self.next.as_ref().and_then(|n| n.frame.pts_seconds);
        if self.stream_reverse {
            match consumed {
                Some(c) if self.wraps_backward(position, c) => true,
                // Already at or below the position: the frames above are gone, unless the frame
                // shown is the answer.
                Some(c) if c <= position + EPS => self
                    .current
                    .as_ref()
                    .and_then(|f| f.pts_seconds)
                    .is_some_and(|p| p == c && covers(p, self.current_successor, position, self.first_pts)),
                _ => {
                    if consumed.is_none() && self.seek_position.is_some_and(|s| position > s + EPS) {
                        return false;
                    }
                    self.finished || next.or(consumed).or(self.seek_position).is_none_or(|f| position >= f - JUMP_THRESHOLD)
                }
            }
        } else {
            let behind = match consumed {
                Some(c) if self.wraps_forward(position, c) => return true,
                Some(c) => position < c - EPS && self.first_pts.is_none_or(|first| c > first + EPS),
                None => next.is_some_and(|n| position < n - EPS && self.first_pts.is_none_or(|first| n > first + EPS)),
            };
            let ahead = !self.finished
                && match next.or(consumed).or(self.seek_position) {
                    Some(f) => position > f + JUMP_THRESHOLD,
                    // Offset start: seek right away, without decoding from the beginning.
                    None => position > OFFSET_START,
                };
            !behind && !ahead
        }
    }

    /// Shows `frame`; true if the current frame changed.
    fn show(&mut self, frame: Arc<VideoFrame>, successor: Option<f64>) -> bool {
        let same = self.current.as_ref().is_some_and(|c| c.pts_seconds.is_some() && c.pts_seconds == frame.pts_seconds);
        if same {
            self.current_successor = successor.or(self.current_successor);
            return false;
        }
        self.current = Some(frame);
        self.current_successor = successor;
        true
    }

    /// Takes `next` out of the stream and shows it if it is closer to `position` than the current
    /// frame; true if the current frame changed.
    fn consume(&mut self, position: f64) -> bool {
        let Some(n) = self.next.take() else { return false };
        let Some(pts) = n.frame.pts_seconds else {
            return self.show(n.frame, n.successor);
        };
        self.consumed = Some((pts, n.lap));
        let current = self.current.as_ref().and_then(|f| f.pts_seconds);
        let current_before = current.is_some_and(|c| c <= position + EPS);
        let better = match current {
            None => true,
            Some(c) if pts <= position + EPS => !current_before || pts >= c,
            // Catching up backwards: show the frames on the way.
            Some(c) => !current_before && pts < c,
        };
        better && self.show(n.frame, n.successor)
    }

    /// Picks the frame at position `position` (seconds). `wait`: `None` to never
    /// block, `Some(delay)` to wait for the wanted frame (locked mode). Returns
    /// true if the current frame changed.
    pub fn advance_to(&mut self, position: f64, wait: Option<Duration>) -> bool {
        let deadline = wait.map(|d| Instant::now() + d);

        // Direction of playback; in a loop, the shortest way between the two positions.
        let mut cut = false;
        if let Some(last) = self.last_position {
            let mut delta = position - last;
            let d = self.duration();
            if self.looping_active && d > 0.0 {
                delta = (delta + d / 2.0).rem_euclid(d) - d / 2.0;
            }
            if delta < -EPS {
                self.backward = Some(true);
                cut = delta < -REVERSE_STEP;
            } else if delta > EPS {
                self.backward = Some(false);
            }
        }
        self.last_position = Some(position);
        // The moves of the position prevail over the announced direction.
        let reverse = match self.backward {
            None => self.reverse_hint,
            Some(down) => down && (self.reverse_hint || self.stream_reverse || !cut),
        };

        // The current frame, or a frame of the cache, answers without the decoder.
        self.settled = true;
        if let Some(pts) = self.current.as_ref().and_then(|f| f.pts_seconds)
            && covers(pts, self.current_successor, position, self.first_pts)
        {
            return false;
        }
        if let Some(hit) = self.cache.lookup(position, self.first_pts) {
            self.cache_hits += 1;
            return self.show(hit.frame, hit.successor);
        }

        let mut change = false;
        let mut sought = 0;
        // A looping stream never ends: never go through the file more than twice in one call.
        let mut laps = 0;
        loop {
            // Is a seek needed? Not while a previous seek has not completed.
            if !self.seek_pending && self.error.is_none() && sought < 2 && !self.reachable(position) {
                self.request_seek(position, reverse);
                sought += 1;
            }
            // In reverse, the first frame at or below the position is the answer.
            if self.stream_reverse
                && let Some((c, lap)) = self.consumed
                && c <= position + EPS
                && !self.wraps_backward(position, c)
                && self.next.as_ref().is_none_or(|n| n.lap == lap)
            {
                break;
            }
            let Some(next) = &self.next else {
                // Receives what is ready without blocking.
                match self.messages.try_recv() {
                    Ok(m) => {
                        self.handle_message(m);
                        continue;
                    }
                    Err(_) => {
                        // Nothing ready: in locked mode we wait, except at end of stream or on error.
                        let should_wait = !self.finished && self.error.is_none();
                        let remaining = deadline.map(|l| l.saturating_duration_since(Instant::now()));
                        let Some(remaining) = remaining.filter(|r| should_wait && !r.is_zero()) else {
                            self.settled = !should_wait;
                            break;
                        };
                        match self.messages.recv_timeout(remaining) {
                            Ok(m) => {
                                self.handle_message(m);
                                continue;
                            }
                            Err(RecvTimeoutError::Timeout) => {
                                self.settled = false;
                                break;
                            }
                            Err(RecvTimeoutError::Disconnected) => {
                                if self.error.is_none() {
                                    self.error = Some(projekt_i18n::t!("video.decode_thread_stopped"));
                                }
                                break;
                            }
                        }
                    }
                }
            };
            // A frame of the next lap of a loop waits until the position has come around
            // (otherwise it would be shown too early: its timestamps restart from the other end).
            let new_lap = self.consumed.is_some_and(|(_, lap)| lap != next.lap);
            let consumed = self.consumed.map_or(0.0, |c| c.0);
            let before = next.frame.pts_seconds.is_none_or(|p| p <= position + EPS);
            let take = if self.stream_reverse {
                !new_lap || position > consumed + EPS
            } else {
                // The position has already wrapped around: the end of the lap is skipped.
                let skip = !new_lap && self.consumed.is_some_and(|(c, _)| self.wraps_forward(position, c));
                skip || (before && (!new_lap || position < consumed - EPS))
            };
            laps += u32::from(new_lap);
            if !take || laps > 2 {
                break;
            }
            change |= self.consume(position);
        }

        // No frame before the position (start of the stream): the first one is authoritative.
        if self.current.is_none()
            && let Some(n) = self.next.take()
        {
            self.consumed = n.frame.pts_seconds.map(|p| (p, n.lap));
            change |= self.show(n.frame, n.successor);
        }
        change
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // The thread stops on its own: we do not wait for it (closing a hardware
        // decoder can take time and must not block rendering).
        self.shared.stop.store(true, Ordering::Relaxed);
        self.thread.take();
    }
}

/// Decoder of the thread and what is known of its stream.
struct Source {
    decoder: VideoDecoder,
    step: f64,
    duration: f64,
    /// Bytes of a frame (estimate before the first conversion).
    frame_bytes: u64,
    shared: Arc<Shared>,
}

impl Source {
    fn seek(&mut self, position: f64) -> Result<(), VideoError> {
        self.shared.decoder_seeks.fetch_add(1, Ordering::Relaxed);
        self.decoder.seek(position)
    }

    /// Timestamp of the frame just decoded, extrapolated if the stream does not give it.
    fn pts(&self, last: &mut Option<f64>) -> f64 {
        let pts = self.decoder.current_pts().or_else(|| last.map(|p| p + self.step)).unwrap_or(0.0);
        *last = Some(pts);
        pts
    }

    fn convert(&mut self, pts: f64) -> Result<VideoFrame, VideoError> {
        let mut image = self.decoder.convert()?;
        image.pts_seconds = Some(pts);
        self.frame_bytes = frame_bytes(&image).max(1);
        Ok(image)
    }

    /// Frames of a reverse block: half of the buffers (one block is sent while the next one is
    /// decoded).
    fn block_frames(&self) -> usize {
        let bytes = self.shared.reverse_bytes.load(Ordering::Relaxed) / 2;
        (bytes / self.frame_bytes).clamp(BLOCK_FRAMES.0, BLOCK_FRAMES.1) as usize
    }
}

/// Forward playback state of the thread.
#[derive(Default)]
struct Forward {
    /// Frames before this timestamp are decoded but not delivered.
    target: Option<f64>,
    last_pts: Option<f64>,
    /// Frames produced since the last seek or start of lap (an empty file does not loop).
    frames_this_lap: u64,
}

/// Block being decoded for reverse playback.
struct Block {
    /// The block holds the last frames strictly before this timestamp.
    limit: f64,
    /// Timestamp of the frame that follows the block, if known.
    successor: Option<f64>,
    /// How far before `limit` the seek aims.
    back: f64,
    /// Convert all the frames, however far from `limit`.
    whole: bool,
    /// Position given to the seek (`None`: not sought yet).
    sought: Option<f64>,
    from: f64,
    skipped: bool,
    decoded: u64,
    last_pts: Option<f64>,
    /// In the order of the file.
    frames: VecDeque<VideoFrame>,
}

impl Block {
    fn new(limit: f64, successor: Option<f64>) -> Self {
        Self {
            limit,
            successor,
            back: 0.0,
            whole: false,
            sought: None,
            from: 0.0,
            skipped: false,
            decoded: 0,
            last_pts: None,
            frames: VecDeque::new(),
        }
    }

    /// Starts the same block again, after a seek that gave nothing.
    fn again(&mut self) {
        (self.sought, self.skipped, self.decoded, self.last_pts) = (None, false, 0, None);
    }
}

/// Reverse playback state of the thread.
struct Reverse {
    /// Frames to send, from the latest to the earliest, with their successor and lap.
    ready: VecDeque<(VideoFrame, Option<f64>, u32)>,
    /// `None`: the start of the file is reached.
    block: Option<Block>,
    lap: u32,
    /// Frames delivered in this lap (an empty file does not loop).
    frames_this_lap: u64,
    end_sent: bool,
}

impl Reverse {
    fn new(position: f64) -> Self {
        Self {
            ready: VecDeque::new(),
            block: Some(Block::new(position + 2.0 * EPS, None)),
            lap: 0,
            frames_this_lap: 0,
            end_sent: false,
        }
    }

    /// One step of decoding of the current block.
    fn decode(&mut self, source: &mut Source) -> Result<(), VideoError> {
        let Some(block) = &mut self.block else { return Ok(()) };
        let Some(sought) = block.sought else {
            // An infinite limit is the end of the file, after a loop.
            let end = if source.duration > 0.0 { block.limit.min(source.duration) } else { block.limit };
            let position = (end - source.step / 2.0 - block.back).max(0.0);
            source.seek(position)?;
            block.sought = Some(position);
            let span = (source.block_frames() + 1) as f64 * source.step;
            block.from = if block.whole { f64::NEG_INFINITY } else { end - span };
            return Ok(());
        };
        let mut after = None;
        if source.decoder.advance()? {
            let pts = source.pts(&mut block.last_pts);
            block.decoded += 1;
            if pts < block.limit - 1e-6 {
                if pts < block.from {
                    block.skipped = true;
                } else {
                    block.frames.push_back(source.convert(pts)?);
                    while block.frames.len() > source.block_frames() {
                        block.frames.pop_front();
                    }
                }
                return Ok(());
            }
            after = Some(pts);
        }

        // The block is complete.
        if block.frames.is_empty() {
            if block.skipped {
                // Irregular timestamps: nothing as close to the limit as expected.
                block.whole = true;
                block.again();
            } else if sought > 0.0 {
                // The seek landed after the limit: aim further back.
                block.back = (block.back * 2.0).max(1.0);
                block.again();
            } else if self.frames_this_lap > 0 && source.shared.looping.load(Ordering::Relaxed) && source.duration > 0.0 {
                self.block = Some(Block::new(f64::INFINITY, None));
                self.lap += 1;
                self.frames_this_lap = 0;
            } else {
                self.block = None;
            }
            return Ok(());
        }
        let mut successor = block.successor.or(after).or(Some(f64::INFINITY));
        let mut limit = block.limit;
        while let Some(frame) = block.frames.pop_back() {
            limit = frame.pts_seconds.unwrap_or(limit);
            self.ready.push_back((frame, successor, self.lap));
            successor = Some(limit);
            self.frames_this_lap += 1;
        }
        self.block = Some(Block::new(limit, successor));
        Ok(())
    }
}

enum Mode {
    Forward(Forward),
    Reverse(Box<Reverse>),
}

/// Decoding thread.
fn worker(path: PathBuf, hw: HwBackend, motion: bool, commands: Receiver<Seek>, messages: SyncSender<Message>, shared: Arc<Shared>) {
    let opts = DecoderOptions { hw, output: FrameFormat::Nv12, allow_software_fallback: true, native: true, motion };
    let decoder = match VideoDecoder::open(&path, opts) {
        Ok(d) => d,
        Err(e) => {
            let _ = messages.send(Message::Error(e.to_string()));
            return;
        }
    };
    let info = decoder.info().clone();
    if messages.send(Message::Opened(Box::new(info.clone()))).is_err() {
        return;
    }
    let source = Source {
        decoder,
        step: if info.fps > 1.0 { 1.0 / info.fps } else { 1.0 / 30.0 },
        duration: info.duration,
        frame_bytes: (FrameFormat::Nv12.byte_size(info.width, info.height) as u64).max(1),
        shared,
    };
    if let Err(e) = decode_loop(source, commands, &messages) {
        let _ = messages.send(Message::Error(e.to_string()));
    }
}

fn decode_loop(mut source: Source, commands: Receiver<Seek>, messages: &SyncSender<Message>) -> Result<(), VideoError> {
    // A position behind the target by a margin of frames is delivered anyway: the
    // choice of the right frame is made on the caller side, on exact timestamps.
    let margin = (3.0 * source.step).max(0.1);
    let shared = source.shared.clone();
    let mut generation = 0u64;
    let mut mode = Mode::Forward(Forward::default());
    let mut finished = false;
    let mut lap = 0u32;
    let mut command: Option<Seek> = None;

    loop {
        if shared.stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        // Pending commands: only the last one matters. At the end of the stream we wait for one.
        if command.is_none() && finished {
            match commands.recv_timeout(Duration::from_millis(10)) {
                Ok(c) => command = Some(c),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
        while let Ok(c) = commands.try_recv() {
            command = Some(c);
        }
        if let Some(c) = command.take() {
            generation = c.generation;
            finished = false;
            mode = if c.reverse {
                Mode::Reverse(Box::new(Reverse::new(c.position)))
            } else {
                source.seek(c.position)?;
                Mode::Forward(Forward { target: Some(c.position - margin), ..Forward::default() })
            };
        }

        match &mut mode {
            Mode::Forward(forward) => {
                if source.decoder.advance()? {
                    let pts = source.pts(&mut forward.last_pts);
                    if forward.target.is_some_and(|t| pts < t) {
                        continue; // before the target: discarded without transfer or conversion
                    }
                    forward.target = None;
                    forward.frames_this_lap += 1;
                    let image = Box::new(source.convert(pts)?);
                    let m = Message::Image { generation, lap, successor: None, image };
                    match send_message(m, messages, &commands, &shared.stop) {
                        SendOutcome::Sent => {}
                        SendOutcome::Stop => return Ok(()),
                        // Seek requested while waiting: apply it right away.
                        SendOutcome::Interrupted(c) => command = Some(c),
                    }
                } else if shared.looping.load(Ordering::Relaxed) && forward.frames_this_lap > 0 {
                    // End of file while looping: restart from the beginning right away, while the
                    // queue still holds the end of the previous lap.
                    source.seek(0.0)?;
                    *forward = Forward::default();
                    lap += 1;
                } else {
                    finished = true;
                    match send_message(Message::End { generation }, messages, &commands, &shared.stop) {
                        SendOutcome::Sent => {}
                        SendOutcome::Stop => return Ok(()),
                        SendOutcome::Interrupted(c) => command = Some(c),
                    }
                }
            }
            Mode::Reverse(reverse) => {
                // Send what fits in the queue without waiting, then decode the next block: it is
                // ready by the time the current one has been shown.
                let mut sent = false;
                while let Some((frame, successor, frame_lap)) = reverse.ready.pop_front() {
                    let m = Message::Image { generation, lap: lap + frame_lap, successor, image: Box::new(frame) };
                    match messages.try_send(m) {
                        Ok(()) => sent = true,
                        Err(TrySendError::Full(Message::Image { successor, image, .. })) => {
                            reverse.ready.push_front((*image, successor, frame_lap));
                            break;
                        }
                        Err(_) => return Ok(()),
                    }
                }
                if reverse.block.is_some() && reverse.ready.len() <= source.block_frames() {
                    reverse.decode(&mut source)?;
                } else if reverse.block.is_none() && reverse.ready.is_empty() && !reverse.end_sent {
                    reverse.end_sent = true;
                    finished = true;
                    match send_message(Message::End { generation }, messages, &commands, &shared.stop) {
                        SendOutcome::Sent => {}
                        SendOutcome::Stop => return Ok(()),
                        SendOutcome::Interrupted(c) => command = Some(c),
                    }
                } else if !sent {
                    match commands.recv_timeout(Duration::from_millis(2)) {
                        Ok(c) => command = Some(c),
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => return Ok(()),
                    }
                }
            }
        }
    }
}

enum SendOutcome {
    Sent,
    Stop,
    /// A command arrived while waiting: the message is not sent.
    Interrupted(Seek),
}

/// Pushes `m` into the bounded queue; when it is full, waits for room while
/// watching the stop flag and the commands.
fn send_message(m: Message, messages: &SyncSender<Message>, commands: &Receiver<Seek>, stop: &AtomicBool) -> SendOutcome {
    let mut m = m;
    loop {
        match messages.try_send(m) {
            Ok(()) => return SendOutcome::Sent,
            Err(TrySendError::Disconnected(_)) => return SendOutcome::Stop,
            Err(TrySendError::Full(rendu)) => m = rendu,
        }
        if stop.load(Ordering::Relaxed) {
            return SendOutcome::Stop;
        }
        match commands.recv_timeout(Duration::from_millis(2)) {
            Ok(c) => return SendOutcome::Interrupted(c),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return SendOutcome::Stop,
        }
    }
}
