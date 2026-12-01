//! Video decoding probe: `projekt-video-probe <file> [--hw auto|cuda|d3d11va|vaapi|aucun]
//! [--images N] [--sortie rgba|nv12]`.
//!
//! Prints the codec, the resolution, the accelerator actually used, the frame formats
//! and the decoding rate (frames/s) for three processing levels: decoding only,
//! decoding + GPU to system memory transfer, decoding + transfer + conversion.

use std::process::ExitCode;
use std::time::Instant;

use projekt_video::{DecodeStage, DecoderOptions, FrameFormat, HwBackend, VideoDecoder};

struct Args {
    file: String,
    hw: HwBackend,
    images: usize,
    output: FrameFormat,
}

fn parse_args() -> Result<Args, String> {
    let mut file = None;
    let (mut hw, mut images, mut output) = (HwBackend::Auto, 0usize, FrameFormat::Rgba);
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--hw" => hw = it.next().ok_or(projekt_i18n::t!("video.probe.hw_needs_value"))?.parse().map_err(|e| format!("{e}"))?,
            "--images" => images = it.next().ok_or(projekt_i18n::t!("video.probe.images_needs_number"))?.parse().map_err(|_| projekt_i18n::t!("video.probe.images_invalid"))?,
            "--sortie" => {
                output = match it.next().ok_or(projekt_i18n::t!("video.probe.output_needs_value"))?.as_str() {
                    "rgba" => FrameFormat::Rgba,
                    "nv12" => FrameFormat::Nv12,
                    autre => return Err(projekt_i18n::t!("video.probe.output_unknown", format = autre)),
                }
            }
            "-h" | "--help" => return Err(String::new()),
            _ if a.starts_with("--") => return Err(projekt_i18n::t!("video.probe.unknown_option", option = a)),
            _ => file = Some(a),
        }
    }
    Ok(Args { file: file.ok_or_else(|| projekt_i18n::t!("video.probe.missing_file"))?, hw, images, output })
}

/// Decodes up to `max` frames (0 = the whole file) and returns (frames, seconds).
fn run_pass(args: &Args, stage: DecodeStage) -> Result<(usize, f64, projekt_video::StreamInfo), String> {
    let opts = DecoderOptions { hw: args.hw, output: args.output, allow_software_fallback: true, ..Default::default() };
    let mut d = VideoDecoder::open(&args.file, opts).map_err(|e| e.to_string())?;
    let t0 = Instant::now();
    let mut n = 0usize;
    let mut bytes = 0usize;
    while args.images == 0 || n < args.images {
        if !d.advance().map_err(|e| e.to_string())? {
            break;
        }
        match stage {
            DecodeStage::Decode => {}
            DecodeStage::Transfer => d.download().map_err(|e| e.to_string())?,
            DecodeStage::Convert => bytes += d.convert().map_err(|e| e.to_string())?.data.len(),
        }
        n += 1;
    }
    let dt = t0.elapsed().as_secs_f64();
    std::hint::black_box(bytes);
    Ok((n, dt, d.info().clone()))
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(m) => {
            if !m.is_empty() {
                eprintln!("{}", projekt_i18n::t!("video.probe.error", message = m));
            }
            eprintln!("{}", projekt_i18n::t!("video.probe.usage"));
            return ExitCode::from(2);
        }
    };
    let t = Instant::now();
    let mut opened = match VideoDecoder::open(&args.file, DecoderOptions { hw: args.hw, output: args.output, allow_software_fallback: true, ..Default::default() }) {
        Ok(d) => d,
        Err(e) => {
            println!("{}", projekt_i18n::t!("video.probe.open_failed", backend = args.hw, e = e));
            return ExitCode::FAILURE;
        }
    };
    let open_ms = t.elapsed().as_secs_f64() * 1000.0;
    let info = opened.info().clone();
    // Primes the formats (decoder / system) before printing.
    let _ = opened.next_frame();
    let info2 = opened.info().clone();
    drop(opened);

    println!("{}", projekt_i18n::t!("video.probe.line_file", file = args.file));
    println!("codec         : {}", info.codec);
    println!("{}", projekt_i18n::t!("video.probe.line_resolution", width = info.width, height = info.height, fps = format!("{:.2}", info.fps)));
    println!("{}", projekt_i18n::t!("video.probe.line_requested", backend = args.hw));
    println!("{}", projekt_i18n::t!("video.probe.line_used", backend = info.backend));
    println!("{}", projekt_i18n::t!("video.probe.line_decoder_format", format = info2.decoder_format));
    println!("{}", projekt_i18n::t!("video.probe.line_system_format", format = info2.system_format));
    println!("{}", projekt_i18n::t!("video.probe.line_output", output = format!("{:?}", args.output)));
    println!("{}", projekt_i18n::t!("video.probe.line_open", open_ms = format!("{open_ms:.1}")));
    for n in &info.notes {
        println!("note          : {n}");
    }
    let mut code = ExitCode::SUCCESS;
    for (name, stage) in [
        (projekt_i18n::t!("video.probe.stage_decode"), DecodeStage::Decode),
        (projekt_i18n::t!("video.probe.stage_transfer"), DecodeStage::Transfer),
        (projekt_i18n::t!("video.probe.stage_convert"), DecodeStage::Convert),
    ] {
        match run_pass(&args, stage) {
            Ok((n, dt, _)) => {
                let rate = if dt > 0.0 { n as f64 / dt } else { 0.0 };
                println!("{}", projekt_i18n::t!("video.probe.stage_result", name = format!("{name:<34}"), n = n, dt = format!("{dt:.2}"), rate = format!("{rate:.1}")));
                println!("RESULTAT\t{}\t{}\t{:?}\t{}\t{n}\t{rate:.1}", info.backend, info.codec, stage, args.file);
            }
            Err(e) => {
                println!("{}", projekt_i18n::t!("video.probe.stage_failed", name = format!("{name:<34}"), e = e));
                code = ExitCode::FAILURE;
            }
        }
    }
    code
}
