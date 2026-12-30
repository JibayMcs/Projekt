//! Captures a source for a few seconds and prints what happens: for trials of the capture on a
//! desktop, outside of Projekt (docs/dev/td/capture-ecran.md).
//!
//! `cargo run -p projekt-video --example screen_probe -- "portal" 10 last.png`

use std::time::{Duration, Instant};

use projekt_video::screen::{CaptureOptions, ScreenCapture, platform_note};

fn main() {
    let mut args = std::env::args().skip(1);
    let source = args.next().unwrap_or_default();
    let seconds = args.next().and_then(|s| s.parse().ok()).unwrap_or(10.0);
    let file = args.next();
    if let Some(note) = platform_note() {
        println!("{note}");
    }
    let capture = ScreenCapture::open(source, CaptureOptions { max_fps: 60.0, ..Default::default() });
    let (start, mut last) = (Instant::now(), None);
    while start.elapsed().as_secs_f32() < seconds {
        let status = Some(capture.status());
        if status != last {
            println!("{:6.2} s  {:?}", start.elapsed().as_secs_f32(), capture.status());
            last = status;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("{} frames, {:.1} per second", capture.sequence(), capture.fps());
    if let (Some(file), Some(frame)) = (file, capture.latest()) {
        let rgba: Vec<u8> = frame.data.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
        match image::save_buffer(&file, &rgba, frame.width, frame.height, image::ColorType::Rgba8) {
            Ok(()) => println!("last frame: {file}"),
            Err(e) => eprintln!("{file}: {e}"),
        }
    }
    let finished = capture.finished_flag();
    drop(capture);
    let start = Instant::now();
    while !finished() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("thread ended: {} ({:.2} s)", finished(), start.elapsed().as_secs_f32());
}
