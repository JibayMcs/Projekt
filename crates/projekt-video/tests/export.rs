//! Video file writing (`ffmpeg` feature): every codec that opens on this machine writes a file
//! that ffprobe reads back with the right number of frames, and an audio track when asked.

#![cfg(feature = "ffmpeg")]

use std::path::Path;
use std::process::Command;

use projekt_video::export::{Codec, EncodeSettings, Recorder, available_encoders};

fn ffprobe(path: &Path, entries: &str, stream: &str) -> Option<String> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-count_frames", "-select_streams", stream, "-show_entries", entries, "-of", "csv=p=0"])
        .arg(path)
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[test]
fn every_available_codec_writes_a_readable_file() {
    if Command::new("ffprobe").arg("-version").output().is_err() {
        eprintln!("test skipped: ffprobe unavailable");
        return;
    }
    let folder = std::env::temp_dir().join(format!("projekt-export-codecs-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut written = 0;
    for codec in [Codec::Auto, Codec::H264, Codec::Hevc, Codec::Av1, Codec::Vp9, Codec::ProRes] {
        let encoders = available_encoders(codec);
        eprintln!("{}: {encoders:?}", codec.name());
        if encoders.is_empty() {
            continue;
        }
        let ext = match codec.extension() {
            "" => "mkv",
            e => e,
        };
        let path = folder.join(format!("{}.{ext}", codec.name()));
        // Multiples of 8: some encoders (libkvazaar, the only HEVC one of the LGPL build) need it.
        let (w, h, fps) = (320u32, 176u32, 30u32);
        let r = Recorder::start(EncodeSettings { path: path.clone(), codec, width: w, height: h, fps, bitrate_mbps: 0.0, audio: true, fragmented: codec == Codec::H264 });
        for k in 0..30u32 {
            let mut img = vec![0u8; (w * h * 4) as usize];
            for (i, p) in img.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                p.copy_from_slice(&[(i as u32 % w * 255 / w) as u8, (k * 8) as u8, 128, 255]);
            }
            r.video(img, i64::from(k)).unwrap();
            let samples: Vec<f32> = (0..1600 * 2).map(|i| ((i / 2) as f32 * 0.05).sin() * 0.3).collect();
            r.audio(samples);
        }
        let status = r.finish();
        assert!(status.error.is_none(), "{}: {:?}", codec.name(), status.error);
        assert_eq!(status.frames, 30);
        let frames = ffprobe(&path, "stream=nb_read_frames", "v:0").unwrap_or_default();
        assert_eq!(frames, "30", "{}: {}", codec.name(), status.encoder.unwrap_or_default());
        let audio = ffprobe(&path, "stream=codec_type", "a:0").unwrap_or_default();
        assert_eq!(audio, "audio", "{}", codec.name());
        written += 1;
    }
    let _ = std::fs::remove_dir_all(&folder);
    assert!(written > 0, "no encoder opens on this machine");
}
