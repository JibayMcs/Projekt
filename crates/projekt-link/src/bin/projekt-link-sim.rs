//! Simulateur du plugin Projekt Link : envoie un transport à 120 bpm, des notes et des macros
//! vers 127.0.0.1:47810 (ou `PROJEKT_LINK_PORT`). Utile pour tester sans Ableton.
//! Usage : projekt-link-sim [secondes] (sans argument : jusqu'à Ctrl+C).

use projekt_link_core::osc::{encode_event, encode_hello};
use projekt_link_core::{Event, VERSION, port_from_env};
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

const BPM: f32 = 120.0;
/// Notes jouées sur le slot 1 : une par temps.
const NOTES: [u8; 4] = [36, 48, 52, 55];

fn main() -> std::io::Result<()> {
    let duration = std::env::args().nth(1).and_then(|a| a.parse::<f32>().ok());
    let dest = SocketAddr::from(([127, 0, 0, 1], port_from_env()));
    let sock = UdpSocket::bind("127.0.0.1:0")?;
    let start = Instant::now();
    let mut buf = Vec::new();
    let mut send = |ev: &Event| {
        encode_event(&mut buf, ev);
        let _ = sock.send_to(&buf, dest);
    };
    println!("projekt-link-sim -> {dest} ({BPM} bpm)");
    let (mut last_beat, mut last_hello, mut last_macro) = (-1i64, None::<Instant>, Instant::now());
    let mut note_off: Option<(u8, Instant)> = None;
    loop {
        let now = Instant::now();
        let t = now.duration_since(start).as_secs_f32();
        if duration.is_some_and(|d| t >= d) {
            break;
        }
        if last_hello.is_none_or(|h| now.duration_since(h) >= Duration::from_secs(2)) {
            let mut b = Vec::new();
            for (slot, kind) in [(1u8, "notes"), (2, "fx")] {
                encode_hello(&mut b, slot, kind, VERSION);
                let _ = sock.send_to(&b, dest);
            }
            last_hello = Some(now);
        }
        let beats = t * BPM / 60.0;
        send(&Event::Transport { playing: true, bpm: BPM, beats, num: 4, den: 4 });
        let beat = beats.floor() as i64;
        if beat != last_beat {
            last_beat = beat;
            let n = NOTES[beat as usize % NOTES.len()];
            send(&Event::Note { slot: 1, note: n, velocity: 0.8, channel: 1 });
            note_off = Some((n, now + Duration::from_millis(300)));
        }
        if let Some((n, at)) = note_off
            && now >= at
        {
            send(&Event::Note { slot: 1, note: n, velocity: 0.0, channel: 1 });
            note_off = None;
        }
        if now.duration_since(last_macro) >= Duration::from_millis(100) {
            last_macro = now;
            for i in 1..=8u8 {
                let v = ((t * 0.25 * i as f32 * std::f32::consts::TAU).sin() + 1.0) / 2.0;
                send(&Event::Macro { slot: 1, index: i, value: v });
            }
            let lvl = (-(beats.fract()) * 3.0).exp();
            send(&Event::Level { slot: 2, rms: lvl * 0.5, peak: lvl });
        }
        std::thread::sleep(Duration::from_micros(16_667));
    }
    Ok(())
}
