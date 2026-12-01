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
            "--hw" => hw = it.next().ok_or("--hw attend une valeur")?.parse().map_err(|e| format!("{e}"))?,
            "--images" => images = it.next().ok_or("--images attend un nombre")?.parse().map_err(|_| "--images : nombre invalide")?,
            "--sortie" => {
                output = match it.next().ok_or("--sortie attend rgba ou nv12")?.as_str() {
                    "rgba" => FrameFormat::Rgba,
                    "nv12" => FrameFormat::Nv12,
                    autre => return Err(format!("--sortie : format inconnu {autre}")),
                }
            }
            "-h" | "--help" => return Err(String::new()),
            _ if a.starts_with("--") => return Err(format!("option inconnue : {a}")),
            _ => file = Some(a),
        }
    }
    Ok(Args { file: file.ok_or("fichier manquant")?, hw, images, output })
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
                eprintln!("erreur : {m}");
            }
            eprintln!("usage : projekt-video-probe <fichier> [--hw auto|cuda|d3d11va|vaapi|aucun] [--images N] [--sortie rgba|nv12]");
            return ExitCode::from(2);
        }
    };
    let t = Instant::now();
    let mut opened = match VideoDecoder::open(&args.file, DecoderOptions { hw: args.hw, output: args.output, allow_software_fallback: true, ..Default::default() }) {
        Ok(d) => d,
        Err(e) => {
            println!("ECHEC ouverture ({}) : {e}", args.hw);
            return ExitCode::FAILURE;
        }
    };
    let open_ms = t.elapsed().as_secs_f64() * 1000.0;
    let info = opened.info().clone();
    // Primes the formats (decoder / system) before printing.
    let _ = opened.next_frame();
    let info2 = opened.info().clone();
    drop(opened);

    println!("fichier       : {}", args.file);
    println!("codec         : {}", info.codec);
    println!("résolution    : {}x{} à {:.2} i/s", info.width, info.height, info.fps);
    println!("demandé       : {}", args.hw);
    println!("utilisé       : {}", info.backend);
    println!("format décodeur : {}", info2.decoder_format);
    println!("format système  : {}", info2.system_format);
    println!("sortie        : {:?}", args.output);
    println!("ouverture     : {open_ms:.1} ms (amorçage compris)");
    for n in &info.notes {
        println!("note          : {n}");
    }
    let mut code = ExitCode::SUCCESS;
    for (name, stage) in [
        ("décodage seul", DecodeStage::Decode),
        ("décodage + transfert", DecodeStage::Transfer),
        ("décodage + transfert + conversion", DecodeStage::Convert),
    ] {
        match run_pass(&args, stage) {
            Ok((n, dt, _)) => {
                let rate = if dt > 0.0 { n as f64 / dt } else { 0.0 };
                println!("{name:<34}: {n} images en {dt:.2} s = {rate:.1} i/s");
                println!("RESULTAT\t{}\t{}\t{:?}\t{}\t{n}\t{rate:.1}", info.backend, info.codec, stage, args.file);
            }
            Err(e) => {
                println!("{name:<34}: ECHEC : {e}");
                code = ExitCode::FAILURE;
            }
        }
    }
    code
}
