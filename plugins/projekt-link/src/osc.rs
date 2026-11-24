//! Encodage OSC 1.0 a la main (un message par datagramme, pas de bundle).
//! `i` = int32 big-endian, `f` = float32 big-endian, `s` = chaine terminee par NUL, alignee sur 4 octets.

use crate::Event;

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

/// `/projekt/hello ,iss slot kind version`
pub fn encode_hello(out: &mut Vec<u8>, slot: u8, kind: &str, version: &str) {
    out.clear();
    put_str(out, "/projekt/hello");
    put_str(out, ",iss");
    put_i(out, slot as i32);
    put_str(out, kind);
    put_str(out, version);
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
}
