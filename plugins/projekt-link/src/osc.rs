//! Encodage OSC 1.0 a la main (un message par datagramme, pas de bundle).
//! `i` = int32 big-endian, `f` = float32 big-endian, `s` = chaine terminee par NUL, alignee sur 4 octets.

use crate::{AudioBlock, Control, Event};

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
#[allow(dead_code)] // le flux audio ecrit son blob sans copie intermediaire ; put_b sert de reference testee
/// Blob : int32 taille, octets, complete a un multiple de 4 par des zeros.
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

/// `/projekt/control` : `s action` puis les arguments de l'action (voir le contrat, version 2).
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

/// `/projekt/audio ,hdiib samplePos beats sampleRate channels pcm` (pcm : int16 little-endian entrelace).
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

/// `/projekt/status ,isifs connected scene capture exportProgress message` (cote Projekt, utile aux tests).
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

/// Contenu d'un message `/projekt/status`.
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub connected: bool,
    pub scene: String,
    /// 0 desarmee, 1 armee, 2 enregistre
    pub capture: i32,
    /// -1 aucun export, 0 a 1 en cours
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

/// Decode un datagramme `/projekt/status`. `None` pour toute autre adresse ou un message mal forme.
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

/// Encode un evenement dans `out` (vide d'abord).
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
    fn hello_fx_chaine_alignee() {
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
    fn note_off_velocite_zero() {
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
    fn types_d_h_b() {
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
        e.extend_from_slice(&[0x40, 0, 0, 0, 0, 0, 0, 0]); // 2.0 en float64
        e.extend_from_slice(&[0, 0, 0xbb, 0x80]); // 48000
        e.extend_from_slice(&[0, 0, 0, 2]);
        e.extend_from_slice(&[0, 0, 0, 8]); // 2 trames * 2 canaux * 2 octets
        e.extend_from_slice(&[1, 0, 0xff, 0xff, 0x34, 0x12, 0x00, 0x80]);
        assert_eq!(v, e);
    }

    #[test]
    fn status_aller_retour_et_octets() {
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
    fn status_refuse_le_reste() {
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
