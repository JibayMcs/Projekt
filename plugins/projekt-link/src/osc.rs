//! Hand-written OSC 1.0 encoding (one message per datagram, no bundle).
//! `i` = int32 big-endian, `f` = float32 big-endian, `s` = NUL-terminated string, aligned on 4 bytes.

use crate::{AudioBlock, Control, ControlMessage, Event};

fn put_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(s.as_bytes());
    out.push(0);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}
fn put_i(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn put_f(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_bits().to_be_bytes());
}

fn put_d(out: &mut Vec<u8>, v: f64) {
    out.extend_from_slice(&v.to_bits().to_be_bytes());
}
fn put_h(out: &mut Vec<u8>, v: i64) {
    out.extend_from_slice(&v.to_be_bytes());
}
#[allow(dead_code)] // the audio stream writes its blob without an intermediate copy; put_b is a tested reference
/// Blob: int32 size, bytes, padded to a multiple of 4 with zeros.
fn put_b(out: &mut Vec<u8>, bytes: &[u8]) {
    put_i(out, bytes.len() as i32);
    out.extend_from_slice(bytes);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

/// `/projekt/hello ,iss slot kind version`
pub fn encode_hello(out: &mut Vec<u8>, slot: u8, kind: &str, version: &str) {
    out.clear();
    put_str(out, "/projekt/hello");
    put_str(out, ",iss");
    put_i(out, slot as i32);
    put_str(out, kind);
    put_str(out, version);
}

/// `/projekt/control`: `s action` then the action arguments (see the contract, version 2).
pub fn encode_control(out: &mut Vec<u8>, c: &Control) {
    out.clear();
    put_str(out, "/projekt/control");
    match *c {
        Control::Scene(n) => {
            put_str(out, ",si");
            put_str(out, "scene");
            put_i(out, n);
        }
        Control::Black(v) => {
            put_str(out, ",sf");
            put_str(out, "black");
            put_f(out, v);
        }
        Control::Fullscreen(on) => {
            put_str(out, ",si");
            put_str(out, "fullscreen");
            put_i(out, on as i32);
        }
        Control::Capture(on) => {
            put_str(out, ",si");
            put_str(out, "capture");
            put_i(out, on as i32);
        }
        Control::Export { width, height, fps } => {
            put_str(out, ",siii");
            put_str(out, "export");
            put_i(out, width);
            put_i(out, height);
            put_i(out, fps);
        }
        Control::ExportCancel => {
            put_str(out, ",s");
            put_str(out, "export_cancel");
        }
    }
}

/// `/projekt/audio ,hdiib samplePos beats sampleRate channels pcm` (pcm: interleaved little-endian int16).
pub fn encode_audio(out: &mut Vec<u8>, b: &AudioBlock) {
    out.clear();
    put_str(out, "/projekt/audio");
    put_str(out, ",hdiib");
    put_h(out, b.sample_pos);
    put_d(out, b.beats);
    put_i(out, b.sample_rate);
    put_i(out, 2);
    let n = b.frames as usize * 2;
    put_i(out, (n * 2) as i32);
    for v in &b.pcm[..n] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

/// `/projekt/status ,isifs connected scene capture exportProgress message` (Projekt side, useful for tests).
pub fn encode_status(out: &mut Vec<u8>, s: &Status) {
    out.clear();
    put_str(out, "/projekt/status");
    put_str(out, ",isifs");
    put_i(out, s.connected as i32);
    put_str(out, &s.scene);
    put_i(out, s.capture);
    put_f(out, s.export_progress);
    put_str(out, &s.message);
}

/// Content of a `/projekt/status` message.
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub connected: bool,
    pub scene: String,
    /// 0 disarmed, 1 armed, 2 recording
    pub capture: i32,
    /// -1 no export, 0 to 1 in progress
    pub export_progress: f32,
    pub message: String,
}

fn take<'a>(buf: &'a [u8], pos: &mut usize, n: usize) -> Option<&'a [u8]> {
    let end = pos.checked_add(n)?;
    let s = buf.get(*pos..end)?;
    *pos = end;
    Some(s)
}
fn take_str(buf: &[u8], pos: &mut usize) -> Option<String> {
    let rest = buf.get(*pos..)?;
    let len = rest.iter().position(|b| *b == 0)?;
    let s = String::from_utf8_lossy(&rest[..len]).into_owned();
    *pos += (len + 1 + 3) / 4 * 4;
    if *pos > buf.len() {
        return None;
    }
    Some(s)
}

/// Decodes a `/projekt/status` datagram. `None` for any other address or a malformed message.
pub fn decode_status(buf: &[u8]) -> Option<Status> {
    let mut pos = 0;
    if take_str(buf, &mut pos)? != "/projekt/status" {
        return None;
    }
    if take_str(buf, &mut pos)? != ",isifs" {
        return None;
    }
    let connected = i32::from_be_bytes(take(buf, &mut pos, 4)?.try_into().ok()?) != 0;
    let scene = take_str(buf, &mut pos)?;
    let capture = i32::from_be_bytes(take(buf, &mut pos, 4)?.try_into().ok()?);
    let export_progress = f32::from_bits(u32::from_be_bytes(take(buf, &mut pos, 4)?.try_into().ok()?));
    let message = take_str(buf, &mut pos)?;
    Some(Status { connected, scene, capture, export_progress, message })
}

/// Decoded OSC argument (types `i`, `f`, `s`, `h`, `d`, `b` of the contract).
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    I(i32),
    F(f32),
    S(String),
    H(i64),
    D(f64),
    B(Vec<u8>),
}

/// Decodes an OSC datagram (single message) into address and arguments. `None` if malformed.
pub fn decode_message(buf: &[u8]) -> Option<(String, Vec<Arg>)> {
    let mut pos = 0;
    let addr = take_str(buf, &mut pos)?;
    let tags = take_str(buf, &mut pos)?;
    let tags = tags.strip_prefix(',')?;
    let mut args = Vec::with_capacity(tags.len());
    for t in tags.chars() {
        let a = match t {
            'i' => Arg::I(i32::from_be_bytes(take(buf, &mut pos, 4)?.try_into().ok()?)),
            'f' => Arg::F(f32::from_bits(u32::from_be_bytes(take(buf, &mut pos, 4)?.try_into().ok()?))),
            's' => Arg::S(take_str(buf, &mut pos)?),
            'h' => Arg::H(i64::from_be_bytes(take(buf, &mut pos, 8)?.try_into().ok()?)),
            'd' => Arg::D(f64::from_bits(u64::from_be_bytes(take(buf, &mut pos, 8)?.try_into().ok()?))),
            'b' => {
                let n = i32::from_be_bytes(take(buf, &mut pos, 4)?.try_into().ok()?);
                let n = usize::try_from(n).ok()?;
                let data = take(buf, &mut pos, n)?.to_vec();
                pos = (pos + 3) / 4 * 4;
                Arg::B(data)
            }
            _ => return None,
        };
        args.push(a);
    }
    Some((addr, args))
}

/// Message received by Projekt (reception side).
#[derive(Clone, Debug, PartialEq)]
pub enum Incoming {
    Hello { slot: u8, kind: String, version: String },
    /// `/projekt/control/hello` of a Projekt Link Control plugin (version 5): Projekt sends its
    /// control messages back to the source address of this datagram.
    ControlHello { slot: u8, version: String },
    Event(Event),
    /// `/projekt/audio` and other known addresses without any state to keep
    Ignored,
}

/// Decodes a datagram from the plugin to Projekt. `None` for an unknown address or a malformed message.
pub fn decode_incoming(buf: &[u8]) -> Option<Incoming> {
    let (addr, a) = decode_message(buf)?;
    let slot = |v: &Arg| match v {
        Arg::I(n) if (1..=16).contains(n) => Some(*n as u8),
        _ => None,
    };
    let int = |v: &Arg| if let Arg::I(n) = v { Some(*n) } else { None };
    let flt = |v: &Arg| if let Arg::F(n) = v { Some(*n) } else { None };
    let text = |v: &Arg| if let Arg::S(n) = v { Some(n.clone()) } else { None };
    match (addr.as_str(), a.as_slice()) {
        ("/projekt/hello", [s, k, v]) => Some(Incoming::Hello { slot: slot(s)?, kind: text(k)?, version: text(v)? }),
        // Version 5. Extra trailing arguments are tolerated.
        ("/projekt/control/hello", [s, v, ..]) => Some(Incoming::ControlHello { slot: slot(s)?, version: text(v)? }),
        ("/projekt/note", [s, n, v, c]) => {
            let note = int(n)?;
            let channel = int(c)?;
            if !(0..=127).contains(&note) || !(1..=16).contains(&channel) {
                return None;
            }
            Some(Incoming::Event(Event::Note { slot: slot(s)?, note: note as u8, velocity: flt(v)?, channel: channel as u8 }))
        }
        ("/projekt/macro", [s, i, v]) => {
            let index = int(i)?;
            if !(1..=8).contains(&index) {
                return None;
            }
            Some(Incoming::Event(Event::Macro { slot: slot(s)?, index: index as u8, value: flt(v)? }))
        }
        ("/projekt/level", [s, r, p]) => Some(Incoming::Event(Event::Level { slot: slot(s)?, rms: flt(r)?, peak: flt(p)? })),
        // Version 4. Extra trailing arguments are tolerated, so that a later version may append some.
        ("/projekt/analysis", [s, rest @ ..]) if rest.len() >= crate::ANALYSIS_VALUES => {
            let mut values = [0.0; crate::ANALYSIS_VALUES];
            for (v, a) in values.iter_mut().zip(rest) {
                *v = flt(a)?;
            }
            Some(Incoming::Event(Event::Analysis { slot: slot(s)?, values }))
        }
        ("/projekt/transport", [p, b, t, n, d]) => Some(Incoming::Event(Event::Transport {
            playing: int(p)? != 0,
            bpm: flt(b)?,
            beats: flt(t)?,
            num: int(n)?,
            den: int(d)?,
        })),
        ("/projekt/control", [act, rest @ ..]) => {
            let c = match (text(act)?.as_str(), rest) {
                ("scene", [n]) => Control::Scene(int(n)?),
                ("black", [v]) => Control::Black(flt(v)?),
                ("fullscreen", [v]) => Control::Fullscreen(int(v)? != 0),
                ("capture", [v]) => Control::Capture(int(v)? != 0),
                ("export", [w, h, f]) => Control::Export { width: int(w)?, height: int(h)?, fps: int(f)? },
                ("export_cancel", []) => Control::ExportCancel,
                _ => return None,
            };
            Some(Incoming::Event(Event::Control(c)))
        }
        ("/projekt/audio", _) => Some(Incoming::Ignored),
        _ => None,
    }
}

/// `/projekt/control/hello ,is slot version` (Projekt Link Control, version 5).
pub fn encode_control_hello(out: &mut Vec<u8>, slot: u8, version: &str) {
    out.clear();
    put_str(out, "/projekt/control/hello");
    put_str(out, ",is");
    put_i(out, slot as i32);
    put_str(out, version);
}

/// Encodes a message from Projekt to the Control plugin of `slot` (version 5). Every message
/// starts with `i slot`; MIDI channels are 1 to 16 on the wire.
pub fn encode_control_message(out: &mut Vec<u8>, slot: u8, m: &ControlMessage) {
    out.clear();
    let ch = |c: u8| i32::from(c & 0x0F) + 1;
    let mut args = |addr: &str, tags: &str, values: &[i32]| {
        put_str(out, addr);
        put_str(out, tags);
        put_i(out, slot as i32);
        for v in values {
            put_i(out, *v);
        }
    };
    match *m {
        ControlMessage::Ack => args("/projekt/control/ack", ",i", &[]),
        ControlMessage::Panic => args("/projekt/control/panic", ",i", &[]),
        ControlMessage::Cc { channel, controller, value } => {
            args("/projekt/control/cc", ",iiii", &[ch(channel), i32::from(controller), i32::from(value)])
        }
        ControlMessage::Note { channel, note, velocity } => {
            args("/projekt/control/note", ",iiii", &[ch(channel), i32::from(note), i32::from(velocity)])
        }
        ControlMessage::Bend { channel, value } => args("/projekt/control/bend", ",iii", &[ch(channel), i32::from(value)]),
        ControlMessage::Pressure { channel, value } => {
            args("/projekt/control/pressure", ",iii", &[ch(channel), i32::from(value)])
        }
        ControlMessage::Program { channel, program } => {
            args("/projekt/control/program", ",iii", &[ch(channel), i32::from(program)])
        }
    }
}

/// Decodes a message from Projekt to a Control plugin: `(slot, message)`. `None` for any other
/// address, a malformed message or a value out of range. Extra trailing arguments are tolerated
/// (later versions may append some).
pub fn decode_control_message(buf: &[u8]) -> Option<(u8, ControlMessage)> {
    let (addr, a) = decode_message(buf)?;
    let int = |i: usize| match a.get(i) {
        Some(Arg::I(n)) => Some(*n),
        _ => None,
    };
    let ranged = |i: usize, max: i32| int(i).filter(|n| (0..=max).contains(n));
    let slot = int(0).filter(|n| (1..=16).contains(n))? as u8;
    // Channel 1-16 on the wire, 0-15 here.
    let channel = || int(1).filter(|n| (1..=16).contains(n)).map(|n| (n - 1) as u8);
    let m = match addr.as_str() {
        "/projekt/control/ack" => ControlMessage::Ack,
        "/projekt/control/panic" => ControlMessage::Panic,
        "/projekt/control/cc" => {
            ControlMessage::Cc { channel: channel()?, controller: ranged(2, 127)? as u8, value: ranged(3, 127)? as u8 }
        }
        "/projekt/control/note" => {
            ControlMessage::Note { channel: channel()?, note: ranged(2, 127)? as u8, velocity: ranged(3, 127)? as u8 }
        }
        "/projekt/control/bend" => ControlMessage::Bend { channel: channel()?, value: ranged(2, 16383)? as u16 },
        "/projekt/control/pressure" => ControlMessage::Pressure { channel: channel()?, value: ranged(2, 127)? as u8 },
        "/projekt/control/program" => ControlMessage::Program { channel: channel()?, program: ranged(2, 127)? as u8 },
        _ => return None,
    };
    Some((slot, m))
}

/// Encodes an event into `out` (cleared first).
pub fn encode_event(out: &mut Vec<u8>, ev: &Event) {
    out.clear();
    match *ev {
        Event::Note { slot, note, velocity, channel } => {
            put_str(out, "/projekt/note");
            put_str(out, ",iifi");
            put_i(out, slot as i32);
            put_i(out, note as i32);
            put_f(out, velocity);
            put_i(out, channel as i32);
        }
        Event::Macro { slot, index, value } => {
            put_str(out, "/projekt/macro");
            put_str(out, ",iif");
            put_i(out, slot as i32);
            put_i(out, index as i32);
            put_f(out, value);
        }
        Event::Level { slot, rms, peak } => {
            put_str(out, "/projekt/level");
            put_str(out, ",iff");
            put_i(out, slot as i32);
            put_f(out, rms);
            put_f(out, peak);
        }
        Event::Analysis { slot, values } => {
            put_str(out, "/projekt/analysis");
            put_str(out, ",ifffffff");
            put_i(out, slot as i32);
            for v in values {
                put_f(out, v);
            }
        }
        Event::Control(c) => encode_control(out, &c),
        Event::Transport { playing, bpm, beats, num, den } => {
            put_str(out, "/projekt/transport");
            put_str(out, ",iffii");
            put_i(out, playing as i32);
            put_f(out, bpm);
            put_f(out, beats);
            put_i(out, num);
            put_i(out, den);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_incoming_round_trip() {
        let mut b = Vec::new();
        encode_hello(&mut b, 4, "master", "0.2");
        assert_eq!(decode_incoming(&b), Some(Incoming::Hello { slot: 4, kind: "master".into(), version: "0.2".into() }));
        for ev in [
            Event::Note { slot: 1, note: 60, velocity: 0.5, channel: 3 },
            Event::Macro { slot: 2, index: 8, value: 0.25 },
            Event::Level { slot: 16, rms: 0.1, peak: 0.2 },
            Event::Analysis { slot: 3, values: [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7] },
            Event::Transport { playing: true, bpm: 120.0, beats: 3.5, num: 4, den: 4 },
            Event::Control(Control::Scene(2)),
            Event::Control(Control::Black(0.5)),
            Event::Control(Control::Fullscreen(true)),
            Event::Control(Control::Capture(false)),
            Event::Control(Control::Export { width: 3840, height: 2160, fps: 60 }),
            Event::Control(Control::ExportCancel),
        ] {
            encode_event(&mut b, &ev);
            assert_eq!(decode_incoming(&b), Some(Incoming::Event(ev)));
        }
        encode_event(&mut b, &Event::Macro { slot: 0, index: 1, value: 0.0 });
        assert_eq!(decode_incoming(&b), None);
        encode_event(&mut b, &Event::Macro { slot: 1, index: 9, value: 0.0 });
        assert_eq!(decode_incoming(&b), None);
        assert_eq!(decode_incoming(b"/projekt/note\0\0\0"), None);
    }

    #[test]
    fn control_messages_round_trip() {
        let mut b = Vec::new();
        encode_control_hello(&mut b, 9, "0.1.0");
        assert_eq!(decode_incoming(&b), Some(Incoming::ControlHello { slot: 9, version: "0.1.0".into() }));
        let all = [
            ControlMessage::Ack,
            ControlMessage::Panic,
            ControlMessage::Cc { channel: 0, controller: 20, value: 127 },
            ControlMessage::Note { channel: 15, note: 60, velocity: 100 },
            ControlMessage::Note { channel: 3, note: 0, velocity: 0 },
            ControlMessage::Bend { channel: 1, value: 16383 },
            ControlMessage::Pressure { channel: 2, value: 64 },
            ControlMessage::Program { channel: 4, program: 7 },
        ];
        for m in all {
            encode_control_message(&mut b, 12, &m);
            assert_eq!(decode_control_message(&b), Some((12, m)), "{m:?}");
            // Older receivers: unknown to the plugin-to-Projekt decoder.
            assert_eq!(decode_incoming(&b), None);
        }
        // Exact bytes of a CC: slot, channel on the wire 1-16.
        encode_control_message(&mut b, 1, &ControlMessage::Cc { channel: 0, controller: 7, value: 99 });
        let mut e = Vec::new();
        e.extend_from_slice(b"/projekt/control/cc\0");
        e.extend_from_slice(b",iiii\0\0\0");
        for v in [1, 1, 7, 99] {
            e.extend_from_slice(&i32::to_be_bytes(v));
        }
        assert_eq!(b, e);
        // A status is not a control message, and values out of range are refused.
        encode_status(
            &mut b,
            &Status { connected: true, scene: String::new(), capture: 0, export_progress: -1.0, message: String::new() },
        );
        assert_eq!(decode_control_message(&b), None);
        let mut bad = Vec::new();
        put_str(&mut bad, "/projekt/control/cc");
        put_str(&mut bad, ",iiii");
        for v in [1, 17, 7, 99] {
            put_i(&mut bad, v);
        }
        assert_eq!(decode_control_message(&bad), None);
        // Extra trailing arguments are accepted.
        let mut more = Vec::new();
        put_str(&mut more, "/projekt/control/note");
        put_str(&mut more, ",iiiif");
        for v in [2, 1, 60, 90] {
            put_i(&mut more, v);
        }
        put_f(&mut more, 0.5);
        assert_eq!(decode_control_message(&more), Some((2, ControlMessage::Note { channel: 0, note: 60, velocity: 90 })));
    }

    fn enc(ev: Event) -> Vec<u8> {
        let mut v = Vec::new();
        encode_event(&mut v, &ev);
        v
    }

    #[test]
    fn hello() {
        let mut v = Vec::new();
        encode_hello(&mut v, 3, "notes", "0.1.0");
        let mut e = Vec::new();
        e.extend_from_slice(b"/projekt/hello\0\0"); // 14 + NUL = 15 -> 16
        e.extend_from_slice(b",iss\0\0\0\0");
        e.extend_from_slice(&[0, 0, 0, 3]);
        e.extend_from_slice(b"notes\0\0\0");
        e.extend_from_slice(b"0.1.0\0\0\0");
        assert_eq!(v, e);
    }

    #[test]
    fn hello_fx_aligned_string() {
        let mut v = Vec::new();
        encode_hello(&mut v, 16, "fx", "1.2.3-x");
        let mut e = Vec::new();
        e.extend_from_slice(b"/projekt/hello\0\0");
        e.extend_from_slice(b",iss\0\0\0\0");
        e.extend_from_slice(&[0, 0, 0, 16]);
        e.extend_from_slice(b"fx\0\0");
        e.extend_from_slice(b"1.2.3-x\0"); // 7 + NUL = 8
        assert_eq!(v, e);
    }

    #[test]
    fn note() {
        let v = enc(Event::Note { slot: 1, note: 60, velocity: 1.0, channel: 1 });
        let mut e = Vec::new();
        e.extend_from_slice(b"/projekt/note\0\0\0"); // 13 + NUL = 14 -> 16
        e.extend_from_slice(b",iifi\0\0\0");
        e.extend_from_slice(&[0, 0, 0, 1]);
        e.extend_from_slice(&[0, 0, 0, 60]);
        e.extend_from_slice(&[0x3f, 0x80, 0, 0]); // 1.0f
        e.extend_from_slice(&[0, 0, 0, 1]);
        assert_eq!(v, e);
    }

    #[test]
    fn note_off_zero_velocity() {
        let v = enc(Event::Note { slot: 2, note: 127, velocity: 0.0, channel: 16 });
        assert_eq!(&v[v.len() - 12..], &[0, 0, 0, 127, 0, 0, 0, 0, 0, 0, 0, 16]);
    }

    #[test]
    fn macro_msg() {
        let v = enc(Event::Macro { slot: 4, index: 8, value: 0.5 });
        let mut e = Vec::new();
        e.extend_from_slice(b"/projekt/macro\0\0");
        e.extend_from_slice(b",iif\0\0\0\0");
        e.extend_from_slice(&[0, 0, 0, 4]);
        e.extend_from_slice(&[0, 0, 0, 8]);
        e.extend_from_slice(&[0x3f, 0, 0, 0]); // 0.5f
        assert_eq!(v, e);
    }

    #[test]
    fn level() {
        let v = enc(Event::Level { slot: 5, rms: 0.25, peak: 1.0 });
        let mut e = Vec::new();
        e.extend_from_slice(b"/projekt/level\0\0");
        e.extend_from_slice(b",iff\0\0\0\0");
        e.extend_from_slice(&[0, 0, 0, 5]);
        e.extend_from_slice(&[0x3e, 0x80, 0, 0]); // 0.25f
        e.extend_from_slice(&[0x3f, 0x80, 0, 0]);
        assert_eq!(v, e);
    }

    #[test]
    fn analysis() {
        let v = enc(Event::Analysis { slot: 7, values: [1.0, 0.5, 0.25, 0.0, 1.0, 0.0, 0.5] });
        let mut e = Vec::new();
        e.extend_from_slice(b"/projekt/analysis\0\0\0"); // 17 + NUL = 18 -> 20
        e.extend_from_slice(b",ifffffff\0\0\0"); // 9 + NUL = 10 -> 12
        e.extend_from_slice(&[0, 0, 0, 7]);
        for f in [[0x3f, 0x80, 0, 0], [0x3f, 0, 0, 0], [0x3e, 0x80, 0, 0], [0, 0, 0, 0], [0x3f, 0x80, 0, 0], [0, 0, 0, 0], [0x3f, 0, 0, 0]] {
            e.extend_from_slice(&f);
        }
        assert_eq!(v, e);
        assert_eq!(v.len(), 64);
    }

    #[test]
    fn analysis_rejects_bad_slots_and_short_messages() {
        let mut b = Vec::new();
        encode_event(&mut b, &Event::Analysis { slot: 0, values: [0.0; 7] });
        assert_eq!(decode_incoming(&b), None);
        encode_event(&mut b, &Event::Analysis { slot: 17, values: [0.0; 7] });
        assert_eq!(decode_incoming(&b), None);
        // Six floats only: malformed.
        let mut short = Vec::new();
        put_str(&mut short, "/projekt/analysis");
        put_str(&mut short, ",iffffff");
        put_i(&mut short, 1);
        for _ in 0..6 {
            put_f(&mut short, 0.5);
        }
        assert_eq!(decode_incoming(&short), None);
        // A later version appending an argument is still read.
        let mut longer = Vec::new();
        put_str(&mut longer, "/projekt/analysis");
        put_str(&mut longer, ",iffffffffi");
        put_i(&mut longer, 2);
        for k in 0..8 {
            put_f(&mut longer, k as f32 / 10.0);
        }
        put_i(&mut longer, 9);
        assert_eq!(
            decode_incoming(&longer),
            Some(Incoming::Event(Event::Analysis { slot: 2, values: [0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6] }))
        );
    }

    /// Version 1 to 3 stream (no `/projekt/analysis`): every message is still decoded as before.
    #[test]
    fn stream_without_analysis_still_accepted() {
        let mut b = Vec::new();
        encode_hello(&mut b, 2, "fx", "0.1.0");
        assert!(matches!(decode_incoming(&b), Some(Incoming::Hello { slot: 2, .. })));
        encode_event(&mut b, &Event::Level { slot: 2, rms: 0.3, peak: 0.6 });
        assert_eq!(decode_incoming(&b), Some(Incoming::Event(Event::Level { slot: 2, rms: 0.3, peak: 0.6 })));
    }

    #[test]
    fn transport() {
        let v = enc(Event::Transport { playing: true, bpm: 120.0, beats: 2.0, num: 7, den: 8 });
        let mut e = Vec::new();
        e.extend_from_slice(b"/projekt/transport\0\0"); // 18 + NUL = 19 -> 20
        e.extend_from_slice(b",iffii\0\0");
        e.extend_from_slice(&[0, 0, 0, 1]);
        e.extend_from_slice(&[0x42, 0xf0, 0, 0]); // 120.0f
        e.extend_from_slice(&[0x40, 0, 0, 0]); // 2.0f
        e.extend_from_slice(&[0, 0, 0, 7]);
        e.extend_from_slice(&[0, 0, 0, 8]);
        assert_eq!(v, e);
        let stopped = enc(Event::Transport { playing: false, bpm: 90.0, beats: 0.0, num: 4, den: 4 });
        assert_eq!(&stopped[28..32], &[0, 0, 0, 0]);
    }

    #[test]
    fn types_d_h_b_decoded() {
        let mut o = Vec::new();
        put_d(&mut o, 1.5);
        assert_eq!(o, [0x3f, 0xf8, 0, 0, 0, 0, 0, 0]);
        o.clear();
        put_h(&mut o, 0x0102030405060708);
        assert_eq!(o, [1, 2, 3, 4, 5, 6, 7, 8]);
        o.clear();
        put_h(&mut o, -1);
        assert_eq!(o, [0xff; 8]);
        o.clear();
        put_b(&mut o, &[9, 8, 7]);
        assert_eq!(o, [0, 0, 0, 3, 9, 8, 7, 0]);
        o.clear();
        put_b(&mut o, &[1, 2, 3, 4]);
        assert_eq!(o, [0, 0, 0, 4, 1, 2, 3, 4]);
        o.clear();
        put_b(&mut o, &[]);
        assert_eq!(o, [0, 0, 0, 0]);
    }

    fn ctl(c: Control) -> Vec<u8> {
        let mut v = Vec::new();
        encode_control(&mut v, &c);
        v
    }

    #[test]
    fn control_scene_black() {
        let mut e = Vec::new();
        e.extend_from_slice(b"/projekt/control\0\0\0\0"); // 16 + NUL = 17 -> 20
        e.extend_from_slice(b",si\0");
        e.extend_from_slice(b"scene\0\0\0");
        e.extend_from_slice(&[0, 0, 0, 16]);
        assert_eq!(ctl(Control::Scene(16)), e);

        let mut e = Vec::new();
        e.extend_from_slice(b"/projekt/control\0\0\0\0");
        e.extend_from_slice(b",sf\0");
        e.extend_from_slice(b"black\0\0\0");
        e.extend_from_slice(&[0x3f, 0, 0, 0]); // 0.5f
        assert_eq!(ctl(Control::Black(0.5)), e);
    }

    #[test]
    fn control_fullscreen_capture() {
        for (c, name) in [(Control::Fullscreen(true), &b"fullscreen\0\0"[..]), (Control::Capture(false), &b"capture\0"[..])] {
            let mut e = Vec::new();
            e.extend_from_slice(b"/projekt/control\0\0\0\0");
            e.extend_from_slice(b",si\0");
            e.extend_from_slice(name);
            e.extend_from_slice(&[0, 0, 0, matches!(c, Control::Fullscreen(true)) as u8]);
            assert_eq!(ctl(c), e);
        }
    }

    #[test]
    fn control_export() {
        let mut e = Vec::new();
        e.extend_from_slice(b"/projekt/control\0\0\0\0");
        e.extend_from_slice(b",siii\0\0\0");
        e.extend_from_slice(b"export\0\0");
        e.extend_from_slice(&[0, 0, 0x0f, 0x00]); // 3840
        e.extend_from_slice(&[0, 0, 0x08, 0x70]); // 2160
        e.extend_from_slice(&[0, 0, 0, 60]);
        assert_eq!(ctl(Control::Export { width: 3840, height: 2160, fps: 60 }), e);
    }

    #[test]
    fn control_export_cancel() {
        let mut e = Vec::new();
        e.extend_from_slice(b"/projekt/control\0\0\0\0");
        e.extend_from_slice(b",s\0\0");
        e.extend_from_slice(b"export_cancel\0\0\0"); // 13 + NUL = 14 -> 16
        assert_eq!(ctl(Control::ExportCancel), e);
    }

    #[test]
    fn audio() {
        let mut b = AudioBlock::empty();
        b.sample_pos = 0x0102030405;
        b.beats = 2.0;
        b.sample_rate = 48000;
        b.frames = 2;
        b.pcm[..4].copy_from_slice(&[1, -1, 0x1234, i16::MIN]);
        let mut v = Vec::new();
        encode_audio(&mut v, &b);
        let mut e = Vec::new();
        e.extend_from_slice(b"/projekt/audio\0\0");
        e.extend_from_slice(b",hdiib\0\0");
        e.extend_from_slice(&[0, 0, 0, 1, 2, 3, 4, 5]);
        e.extend_from_slice(&[0x40, 0, 0, 0, 0, 0, 0, 0]); // 2.0 as float64
        e.extend_from_slice(&[0, 0, 0xbb, 0x80]); // 48000
        e.extend_from_slice(&[0, 0, 0, 2]);
        e.extend_from_slice(&[0, 0, 0, 8]); // 2 frames * 2 channels * 2 bytes
        e.extend_from_slice(&[1, 0, 0xff, 0xff, 0x34, 0x12, 0x00, 0x80]);
        assert_eq!(v, e);
    }

    #[test]
    fn status_round_trip_and_bytes() {
        let s = Status {
            connected: true,
            scene: "Scene 3".into(),
            capture: 2,
            export_progress: 0.25,
            message: "ok".into(),
        };
        let mut v = Vec::new();
        encode_status(&mut v, &s);
        let mut e = Vec::new();
        e.extend_from_slice(b"/projekt/status\0"); // 15 + NUL = 16
        e.extend_from_slice(b",isifs\0\0");
        e.extend_from_slice(&[0, 0, 0, 1]);
        e.extend_from_slice(b"Scene 3\0");
        e.extend_from_slice(&[0, 0, 0, 2]);
        e.extend_from_slice(&[0x3e, 0x80, 0, 0]);
        e.extend_from_slice(b"ok\0\0");
        assert_eq!(v, e);
        assert_eq!(decode_status(&v), Some(s));
    }

    #[test]
    fn status_rejects_the_rest() {
        assert_eq!(decode_status(b"/projekt/hello\0\0,iss\0\0\0\0"), None);
        assert_eq!(decode_status(&[]), None);
        let mut v = Vec::new();
        encode_status(
            &mut v,
            &Status { connected: true, scene: "a".into(), capture: 0, export_progress: -1.0, message: "m".into() },
        );
        v.truncate(v.len() - 4);
        assert_eq!(decode_status(&v), None);
    }
}
