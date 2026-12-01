//! Video player: decoding runs in a dedicated thread, never in the calling one.
//!
//! The thread opens the file (NVDEC, VAAPI, D3D11VA or software, see [`HwBackend`]), decodes
//! to NV12 (or to `Yuv16` for wide videos: 10 bits, 4:2:2, 4:4:4) and pushes the frames into a **bounded** queue: when it is full, the thread
//! waits. The caller only asks for "the frame at position `t`" with
//! [`Player::advance_to`]: it reads the queue without ever decoding itself.
//!
//! Two ways to use it:
//! - **free** (`wait = None`): takes what is already ready, never blocking;
//! - **locked** (`wait = Some(delay)`): the call waits for the wanted frame, so the result
//! depends only on `t` (same position, same frame), not on the speed of the machine.
//!
//! The wanted frame at position `t` is the one whose timestamp is the greatest among
//! those lower than or equal to `t` (the first frame if `t` precedes the whole stream). A jump
//! backwards, or a large jump forwards, triggers a `seek` in the thread.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError, channel, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::decoder::{DecoderOptions, StreamInfo, VideoDecoder};
use crate::{FrameFormat, HwBackend, VideoFrame};

/// At most this many frames decoded in advance (size of the bounded queue).
pub const QUEUE_CAPACITY: usize = 6;
/// Tolerance on timestamp comparisons (seconds).
const EPS: f64 = 1e-3;
/// Beyond this forward gap, we seek rather than decode everything.
const JUMP_THRESHOLD: f64 = 2.0;
/// Start position beyond which we seek instead of decoding from the beginning.
const OFFSET_START: f64 = 0.5;

enum Command {
    Seek { generation: u64, position: f64 },
}

enum Message {
    Opened(Box<StreamInfo>),
    /// `lap`: loop lap number of the thread (0 at the start, +1 each time it restarts from the beginning).
    Image { generation: u64, lap: u32, image: Box<VideoFrame> },
    End { generation: u64 },
    Error(String),
}

/// Player of a video file, caller side (see the module).
pub struct Player {
    commands: Sender<Command>,
    messages: Receiver<Message>,
    stop: Arc<AtomicBool>,
    /// Playback is looping: the thread restarts on its own from the beginning at the end of the file.
    looping: Arc<AtomicBool>,
    looping_active: bool,
    thread: Option<JoinHandle<()>>,
    generation: u64,
    info: Option<StreamInfo>,
    error: Option<String>,
    current: Option<VideoFrame>,
    next: Option<VideoFrame>,
    /// Loop lap of `next` and of `current` (`None`: no frame yet since the last seek, any
    /// dernier seek, toute image convient).
    next_lap: u32,
    current_lap: Option<u32>,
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
        let stop = Arc::new(AtomicBool::new(false));
        let stop_worker = stop.clone();
        let looping = Arc::new(AtomicBool::new(false));
        let looping_worker = looping.clone();
        let thread = std::thread::Builder::new()
            .name("projekt-video".into())
            .spawn(move || worker(path, hw, motion, cmd_rx, msg_tx, stop_worker, looping_worker))
            .ok();
        Player {
            commands: cmd_tx,
            messages: msg_rx,
            stop,
            looping,
            looping_active: false,
            thread,
            generation: 0,
            info: None,
            error: None,
            current: None,
            next: None,
            next_lap: 0,
            current_lap: None,
            finished: false,
            seek_pending: false,
            first_pts: None,
            decoded: 0,
            seeks: 0,
        }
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

    /// Duration of the stream in seconds (0 while unknown).
    pub fn duration(&self) -> f64 {
        self.info.as_ref().map_or(0.0, |i| i.duration)
    }

    /// Image actuellement choisie.
    pub fn current(&self) -> Option<&VideoFrame> {
        self.current.as_ref()
    }

    /// Number of frames decoded (and received in the queue) since opening.
    pub fn decoded(&self) -> u64 {
        self.decoded
    }

    /// Turns looping on or off. When looping, the decoding thread restarts from the beginning at the end of the
    /// file without waiting for the caller: the first frames of the next lap are already in the
    /// queue when the position comes back to the start, so no stutter (no `seek` at that moment).
    pub fn set_looping(&mut self, looping: bool) {
        if looping == self.looping_active {
            return;
        }
        self.looping_active = looping;
        self.looping.store(looping, Ordering::Relaxed);
        // The stream had already stopped at the end: restart it (otherwise the loop would not happen).
        if looping && self.finished && self.error.is_none() {
            self.request_seek(0.0);
        }
    }

    /// Number of seeks requested from the decoder since opening: continuous playback,
    /// boucle comprise, n'en demande aucun.
    pub fn seeks(&self) -> u32 {
        self.seeks
    }

    fn handle_message(&mut self, m: Message) {
        match m {
            Message::Opened(i) => self.info = Some(*i),
            Message::Error(e) => self.error = Some(e),
            Message::End { generation } if generation == self.generation => self.finished = true,
            Message::Image { generation, lap, image } if generation == self.generation => {
                self.decoded += 1;
                self.seek_pending = false;
                if self.first_pts.is_none() && generation == 0 {
                    self.first_pts = image.pts_seconds;
                }
                self.next = Some(*image);
                self.next_lap = lap;
            }
            // Frame or end of a stale generation (before a seek): ignored.
            Message::Image { .. } | Message::End { .. } => {}
        }
    }

    fn request_seek(&mut self, position: f64) {
        self.generation += 1;
        self.seeks += 1;
        self.next = None;
        self.current_lap = None;
        self.finished = false;
        self.seek_pending = true;
        let _ = self.commands.send(Command::Seek { generation: self.generation, position });
    }

    /// Picks the frame at position `position` (seconds). `wait`: `None` to never
    /// block, `Some(delay)` to wait for the wanted frame (locked mode). Returns
    /// true if the current frame changed.
    pub fn advance_to(&mut self, position: f64, wait: Option<Duration>) -> bool {
        let deadline = wait.map(|d| Instant::now() + d);
        let mut change = false;

        // Is a seek needed? Not while a previous seek has not completed.
        if !self.seek_pending && self.error.is_none() {
            let last = self.next.as_ref().or(self.current.as_ref()).and_then(|f| f.pts_seconds);
            let duration = self.duration();
            let target_behind = self.current.as_ref().and_then(|f| f.pts_seconds).is_some_and(|p| {
                // Back to the start of a loop: the thread has already restarted from the beginning, we chain on.
                let lap = self.looping_active
                    && duration > 0.0
                    && p >= (duration - 0.5).max(duration * 0.5)
                    && position < JUMP_THRESHOLD
                    && !self.finished;
                position < p - EPS && self.first_pts.is_none_or(|premier| p > premier + EPS) && !lap
            });
            let target_ahead = match last {
                Some(p) => position > p + JUMP_THRESHOLD,
                // Offset start: seek right away, without decoding from the beginning.
                None => self.current.is_none() && self.decoded == 0 && position > OFFSET_START,
            };
            if target_behind || target_ahead {
                self.request_seek(position);
            }
        }

        loop {
            if self.next.is_none() {
                // Receives what is ready without blocking.
                match self.messages.try_recv() {
                    Ok(m) => {
                        self.handle_message(m);
                        continue;
                    }
                    Err(_) => {
                        // Nothing ready: in locked mode we wait, except at end of stream or on error.
                        let should_wait = deadline.is_some() && !self.finished && self.error.is_none();
                        let remaining = deadline.map(|l| l.saturating_duration_since(Instant::now()));
                        if !should_wait || remaining.is_none_or(|r| r.is_zero()) {
                            break;
                        }
                        match self.messages.recv_timeout(remaining.unwrap()) {
                            Ok(m) => {
                                self.handle_message(m);
                                continue;
                            }
                            Err(RecvTimeoutError::Timeout) => break,
                            Err(RecvTimeoutError::Disconnected) => {
                                if self.error.is_none() {
                                    self.error = Some(projekt_i18n::t!("video.decode_thread_stopped"));
                                }
                                break;
                            }
                        }
                    }
                }
            }
            if let Some(s) = &self.next {
                // A frame of the next lap of a loop waits until the position has come around
                // (otherwise it would be shown too early: its timestamps restart from zero).
                let current_pts = self.current.as_ref().and_then(|f| f.pts_seconds);
                let its_turn = match (self.current_lap, current_pts) {
                    (Some(t), Some(p)) if self.next_lap != t => position < p - EPS,
                    _ => true,
                };
                // A frame without a timestamp is shown as soon as it arrives.
                if its_turn && s.pts_seconds.is_none_or(|p| p <= position + EPS) {
                    self.current = self.next.take();
                    self.current_lap = Some(self.next_lap);
                    change = true;
                    continue;
                }
            }
            break;
        }

        // No frame before the position (start of the stream): the first one is authoritative.
        if self.current.is_none()
            && let Some(s) = self.next.take()
        {
            self.current = Some(s);
            self.current_lap = Some(self.next_lap);
            change = true;
        }
        change
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // The thread stops on its own: we do not wait for it (closing a hardware
        // decoder can take time and must not block rendering).
        self.stop.store(true, Ordering::Relaxed);
        self.thread.take();
    }
}

/// Decoding thread.
fn worker(
    path: PathBuf,
    hw: HwBackend,
    motion: bool,
    commands: Receiver<Command>,
    messages: SyncSender<Message>,
    stop: Arc<AtomicBool>,
    looping: Arc<AtomicBool>,
) {
    let opts = DecoderOptions { hw, output: FrameFormat::Nv12, allow_software_fallback: true, native: true, motion };
    let mut decoder = match VideoDecoder::open(&path, opts) {
        Ok(d) => d,
        Err(e) => {
            let _ = messages.send(Message::Error(e.to_string()));
            return;
        }
    };
    let fps = decoder.info().fps;
    let step = if fps > 1.0 { 1.0 / fps } else { 1.0 / 30.0 };
    // A position behind the target by a margin of frames is delivered anyway: the
    // choice of the right frame is made on the caller side, on exact timestamps.
    let margin = (3.0 * step).max(0.1);
    if messages.send(Message::Opened(Box::new(decoder.info().clone()))).is_err() {
        return;
    }

    let mut generation = 0u64;
    let mut target: Option<f64> = None;
    let mut finished = false;
    let mut last_pts: Option<f64> = None;
    // Frames produced since the last seek or start of lap (an empty file does not loop).
    let mut frames_this_lap = 0u64;
    let mut lap = 0u32;

    'outer: loop {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        // Pending commands; at the end of the stream we wait for a command (or the stop).
        loop {
            let cmd = if finished {
                match commands.recv_timeout(Duration::from_millis(10)) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        continue 'outer;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                commands.try_recv().ok()
            };
            match cmd {
                Some(Command::Seek { generation: g, position }) => {
                    match decoder.seek(position) {
                        Ok(()) => {
                            generation = g;
                            target = Some(position - margin);
                            finished = false;
                            last_pts = None;
                            frames_this_lap = 0;
                        }
                        Err(e) => {
                            let _ = messages.send(Message::Error(e.to_string()));
                            return;
                        }
                    }
                }
                None => break,
            }
        }

        match decoder.advance() {
            Ok(true) => {
                let pts = decoder.current_pts().or_else(|| last_pts.map(|p| p + step)).or(Some(0.0));
                last_pts = pts;
                if let (Some(c), Some(p)) = (target, pts) {
                    if p < c {
                        continue; // before the target: discarded without transfer or conversion
                    }
                    target = None;
                }
                frames_this_lap += 1;
                match decoder.convert() {
                    Ok(mut image) => {
                        image.pts_seconds = pts;
                        let m = Message::Image { generation, lap, image: Box::new(image) };
                        match send_message(m, &messages, &commands, &stop) {
                            SendOutcome::Sent => {}
                            SendOutcome::Stop => return,
                            SendOutcome::Interrupted(Command::Seek { generation: g, position }) => {
                                // Seek requested while waiting: apply it right away.
                                match decoder.seek(position) {
                                    Ok(()) => {
                                        generation = g;
                                        target = Some(position - margin);
                                        finished = false;
                                        last_pts = None;
                                        frames_this_lap = 0;
                                    }
                                    Err(e) => {
                                        let _ = messages.send(Message::Error(e.to_string()));
                                        return;
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => {
                        let _ = messages.send(Message::Error(e.to_string()));
                        return;
                    }
                }
            }
            Ok(false) if looping.load(Ordering::Relaxed) && frames_this_lap > 0 => {
                // End of file while looping: restart from the beginning right away, while the
                // queue still holds the end of the previous lap.
                match decoder.seek(0.0) {
                    Ok(()) => {
                        target = None;
                        last_pts = None;
                        frames_this_lap = 0;
                        lap += 1;
                    }
                    Err(e) => {
                        let _ = messages.send(Message::Error(e.to_string()));
                        return;
                    }
                }
            }
            Ok(false) => {
                finished = true;
                if let SendOutcome::Stop = send_message(Message::End { generation }, &messages, &commands, &stop) {
                    return;
                }
            }
            Err(e) => {
                let _ = messages.send(Message::Error(e.to_string()));
                return;
            }
        }
    }
}

enum SendOutcome {
    Sent,
    Stop,
    /// A command arrived while waiting: the message is not sent.
    Interrupted(Command),
}

/// Pushes `m` into the bounded queue; when it is full, waits for room while
/// watching the stop flag and the commands.
fn send_message(m: Message, messages: &SyncSender<Message>, commands: &Receiver<Command>, stop: &AtomicBool) -> SendOutcome {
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
