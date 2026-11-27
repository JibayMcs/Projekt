//! Sonde de décodage vidéo : `projekt-video-probe <fichier> [--hw auto|cuda|d3d11va|vaapi|aucun]
//! [--images N] [--sortie rgba|nv12]`.
//!
//! Affiche le codec, la résolution, l'accélérateur réellement utilisé, les formats d'images
//! et la cadence de décodage (images/s) pour trois niveaux de traitement : décodage seul,
//! décodage + transfert GPU vers mémoire système, décodage + transfert + conversion.

use std::process::ExitCode;
use std::time::Instant;

use projekt_video::{DecodeStage, DecoderOptions, FrameFormat, HwBackend, VideoDecoder};

struct Args {
    fichier: String,
    hw: HwBackend,
    images: usize,
    sortie: FrameFormat,
}

fn lire_args() -> Result<Args, String> {
    let mut fichier = None;
    let (mut hw, mut images, mut sortie) = (HwBackend::Auto, 0usize, FrameFormat::Rgba);
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--hw" => hw = it.next().ok_or("--hw attend une valeur")?.parse().map_err(|e| format!("{e}"))?,
            "--images" => images = it.next().ok_or("--images attend un nombre")?.parse().map_err(|_| "--images : nombre invalide")?,
            "--sortie" => {
                sortie = match it.next().ok_or("--sortie attend rgba ou nv12")?.as_str() {
                    "rgba" => FrameFormat::Rgba,
                    "nv12" => FrameFormat::Nv12,
                    autre => return Err(format!("--sortie : format inconnu {autre}")),
                }
            }
            "-h" | "--help" => return Err(String::new()),
            _ if a.starts_with("--") => return Err(format!("option inconnue : {a}")),
            _ => fichier = Some(a),
        }
    }
    Ok(Args { fichier: fichier.ok_or("fichier manquant")?, hw, images, sortie })
}

/// Décode jusqu'à `max` images (0 = tout le fichier) et rend (images, secondes).
fn passe(args: &Args, etape: DecodeStage) -> Result<(usize, f64, projekt_video::StreamInfo), String> {
    let opts = DecoderOptions { hw: args.hw, output: args.sortie, allow_software_fallback: true, ..Default::default() };
    let mut d = VideoDecoder::open(&args.fichier, opts).map_err(|e| e.to_string())?;
    let t0 = Instant::now();
    let mut n = 0usize;
    let mut octets = 0usize;
    while args.images == 0 || n < args.images {
        if !d.advance().map_err(|e| e.to_string())? {
            break;
        }
        match etape {
            DecodeStage::Decode => {}
            DecodeStage::Transfer => d.download().map_err(|e| e.to_string())?,
            DecodeStage::Convert => octets += d.convert().map_err(|e| e.to_string())?.data.len(),
        }
        n += 1;
    }
    let dt = t0.elapsed().as_secs_f64();
    std::hint::black_box(octets);
    Ok((n, dt, d.info().clone()))
}

fn main() -> ExitCode {
    let args = match lire_args() {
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
    let mut ouverture = match VideoDecoder::open(&args.fichier, DecoderOptions { hw: args.hw, output: args.sortie, allow_software_fallback: true, ..Default::default() }) {
        Ok(d) => d,
        Err(e) => {
            println!("ECHEC ouverture ({}) : {e}", args.hw);
            return ExitCode::FAILURE;
        }
    };
    let duree_ouverture = t.elapsed().as_secs_f64() * 1000.0;
    let info = ouverture.info().clone();
    // Amorce les formats (décodeur / système) avant l'affichage.
    let _ = ouverture.next_frame();
    let info2 = ouverture.info().clone();
    drop(ouverture);

    println!("fichier       : {}", args.fichier);
    println!("codec         : {}", info.codec);
    println!("résolution    : {}x{} à {:.2} i/s", info.width, info.height, info.fps);
    println!("demandé       : {}", args.hw);
    println!("utilisé       : {}", info.backend);
    println!("format décodeur : {}", info2.decoder_format);
    println!("format système  : {}", info2.system_format);
    println!("sortie        : {:?}", args.sortie);
    println!("ouverture     : {duree_ouverture:.1} ms (amorçage compris)");
    for n in &info.notes {
        println!("note          : {n}");
    }
    let mut code = ExitCode::SUCCESS;
    for (nom, etape) in [
        ("décodage seul", DecodeStage::Decode),
        ("décodage + transfert", DecodeStage::Transfer),
        ("décodage + transfert + conversion", DecodeStage::Convert),
    ] {
        match passe(&args, etape) {
            Ok((n, dt, _)) => {
                let cadence = if dt > 0.0 { n as f64 / dt } else { 0.0 };
                println!("{nom:<34}: {n} images en {dt:.2} s = {cadence:.1} i/s");
                println!("RESULTAT\t{}\t{}\t{:?}\t{}\t{n}\t{cadence:.1}", info.backend, info.codec, etape, args.fichier);
            }
            Err(e) => {
                println!("{nom:<34}: ECHEC : {e}");
                code = ExitCode::FAILURE;
            }
        }
    }
    code
}
