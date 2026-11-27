//! Formats vidéo larges (HEVC 10 bits, ProRes, 4:4:4), vecteurs de mouvement, rotation et
//! boucle, sur des vidéos générées par le binaire `ffmpeg` dans un dossier temporaire (rien
//! n'est versionné). Sans `ffmpeg` dans le PATH, ou sans l'encodeur voulu, le test est sauté.
//! Lancer : `cargo test -p projekt-video --features ffmpeg --release --test formats`.
#![cfg(feature = "ffmpeg")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use projekt_video::{DecoderOptions, FrameFormat, HwBackend, Lecteur, VideoDecoder, VideoFrame};

fn dossier(nom: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("projekt-video-formats-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn ffmpeg(args: &[&str]) -> bool {
    Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(args)
        .status()
        .is_ok_and(|s| s.success())
}

/// Génère une mire `testsrc2` ; `None` si ffmpeg ou l'encodeur manque.
fn mire(d: &Path, nom: &str, taille: &str, fps: u32, secondes: f32, encodage: &[&str]) -> Option<PathBuf> {
    let sortie = d.join(nom);
    let source = format!("testsrc2=size={taille}:rate={fps}");
    let t = secondes.to_string();
    let mut args = vec!["-f", "lavfi", "-i", &source, "-t", &t];
    args.extend_from_slice(encodage);
    args.extend_from_slice(&["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"]);
    let s = sortie.to_string_lossy().into_owned();
    args.push(&s);
    ffmpeg(&args).then_some(sortie)
}

/// Première image décodée par ffmpeg lui-même, en brut dans le format de pixels `pix_fmt`.
fn reference(video: &Path, pix_fmt: &str) -> Vec<u8> {
    let sortie = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(video)
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", pix_fmt, "-"])
        .output()
        .expect("ffmpeg");
    assert!(sortie.status.success());
    sortie.stdout
}

fn premiere_image(video: &Path, hw: HwBackend) -> (VideoFrame, projekt_video::StreamInfo) {
    let opts = DecoderOptions { hw, output: FrameFormat::Nv12, natif: true, ..Default::default() };
    let mut d = VideoDecoder::open(video, opts).expect("ouverture");
    let f = d.next_frame().expect("décodage").expect("une image");
    (f, d.info().clone())
}

fn echantillons(octets: &[u8]) -> Vec<u16> {
    octets.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect()
}

/// Compare une image `Yuv16` (plans Y et UV entrelacé) à la référence planaire de ffmpeg
/// (Y, U, V à la suite) ; renvoie l'écart moyen en unités de 1/`unite_ref`.
fn ecart_moyen(f: &VideoFrame, reference: &[u8], unite_ref: f64) -> f64 {
    assert_eq!(f.format, FrameFormat::Yuv16);
    let (w, h) = (f.width as usize, f.height as usize);
    let (cw, ch) = (f.chroma_largeur as usize, f.chroma_hauteur as usize);
    let ours = echantillons(&f.data);
    let theirs = echantillons(reference);
    assert_eq!(ours.len(), w * h + cw * ch * 2);
    assert_eq!(theirs.len(), w * h + cw * ch * 2, "taille de la référence");
    let echelle = unite_ref / f64::from(f.unite);
    let mut total = 0.0;
    for i in 0..w * h {
        total += (f64::from(ours[i]) * echelle - f64::from(theirs[i])).abs();
    }
    for i in 0..cw * ch {
        let (u, v) = (ours[w * h + i * 2], ours[w * h + i * 2 + 1]);
        total += (f64::from(u) * echelle - f64::from(theirs[w * h + i])).abs();
        total += (f64::from(v) * echelle - f64::from(theirs[w * h + cw * ch + i])).abs();
    }
    total / (w * h + cw * ch * 2) as f64
}

#[test]
fn hevc_10_bits_4k_en_logiciel_est_identique_a_ffmpeg() {
    let d = dossier("hevc");
    let Some(v) = mire(
        &d,
        "hevc10.mp4",
        "3840x2160",
        24,
        0.25,
        &["-c:v", "libx265", "-preset", "ultrafast", "-x265-params", "log-level=error", "-pix_fmt", "yuv420p10le", "-profile:v", "main10"],
    ) else {
        eprintln!("test sauté : ffmpeg ou libx265 absent");
        return;
    };
    let (f, info) = premiere_image(&v, HwBackend::Aucun);
    assert_eq!((f.width, f.height), (3840, 2160));
    assert_eq!((f.chroma_largeur, f.chroma_hauteur), (1920, 1080));
    assert_eq!(f.unite, 1024.0);
    assert_eq!(info.backend, HwBackend::Aucun);
    assert!(!f.plage_complete);
    let ecart = ecart_moyen(&f, &reference(&v, "yuv420p10le"), 1024.0);
    assert_eq!(ecart, 0.0, "le décodeur logiciel doit rendre exactement les échantillons de ffmpeg");
    // La mire n'est pas uniforme.
    let y = echantillons(&f.data[..3840 * 2160 * 2]);
    assert!(y.iter().step_by(997).any(|v| v.abs_diff(y[0]) > 100));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn hevc_10_bits_4k_avec_acceleration_materielle() {
    let d = dossier("hevc-hw");
    let Some(v) = mire(
        &d,
        "hevc10.mp4",
        "3840x2160",
        24,
        0.25,
        &["-c:v", "libx265", "-preset", "ultrafast", "-x265-params", "log-level=error", "-pix_fmt", "yuv420p10le", "-profile:v", "main10"],
    ) else {
        eprintln!("test sauté : ffmpeg ou libx265 absent");
        return;
    };
    let (f, info) = premiere_image(&v, HwBackend::Auto);
    eprintln!("accélérateur : {} ({} -> {}) {:?}", info.backend, info.decoder_format, info.system_format, info.notes);
    // Matériel (P010, valeurs à gauche) ou repli logiciel : même image à l'arrondi près.
    if info.backend == HwBackend::Aucun {
        assert_eq!(f.unite, 1024.0);
    } else {
        assert_eq!(f.unite, 65536.0, "le décodage matériel 10 bits rend du P010");
    }
    let ecart = ecart_moyen(&f, &reference(&v, "yuv420p10le"), 1024.0);
    assert!(ecart < 1.5, "écart moyen {ecart:.3} (sur 1024) avec {}", info.backend);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn prores_422_4k_en_10_bits() {
    let d = dossier("prores");
    let Some(v) = mire(&d, "prores.mov", "3840x2160", 24, 0.25, &["-c:v", "prores_ks", "-profile:v", "3", "-pix_fmt", "yuv422p10le"]) else {
        eprintln!("test sauté : ffmpeg ou prores_ks absent");
        return;
    };
    let (f, info) = premiere_image(&v, HwBackend::Auto);
    assert_eq!(info.backend, HwBackend::Aucun, "ProRes se décode en logiciel : {:?}", info.notes);
    assert_eq!((f.width, f.height), (3840, 2160));
    assert_eq!((f.chroma_largeur, f.chroma_hauteur), (1920, 2160));
    assert_eq!(f.unite, 1024.0);
    assert_eq!(ecart_moyen(&f, &reference(&v, "yuv422p10le"), 1024.0), 0.0);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn prores_444_et_h264_422_sont_empaquetes() {
    let d = dossier("autres");
    if let Some(v) = mire(&d, "p444.mov", "640x360", 24, 0.25, &["-c:v", "prores_ks", "-profile:v", "4", "-pix_fmt", "yuv444p10le"]) {
        let (f, _) = premiere_image(&v, HwBackend::Aucun);
        assert_eq!((f.chroma_largeur, f.chroma_hauteur), (640, 360));
        // ProRes 4444 se décode en 12 bits.
        assert_eq!(f.unite, 4096.0);
        assert_eq!(ecart_moyen(&f, &reference(&v, "yuv444p12le"), 4096.0), 0.0);
    } else {
        eprintln!("test sauté : prores_ks absent");
    }
    // 8 bits 4:2:2 : élargi à 16 bits, unité 256.
    if let Some(v) = mire(&d, "h422.mp4", "640x360", 24, 0.25, &["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv422p"]) {
        let (f, _) = premiere_image(&v, HwBackend::Aucun);
        assert_eq!(f.format, FrameFormat::Yuv16);
        assert_eq!((f.unite, f.chroma_largeur, f.chroma_hauteur), (256.0, 320, 360));
        let brut = reference(&v, "yuv422p");
        let ours = echantillons(&f.data);
        assert!((0..640 * 360).all(|i| ours[i] == u16::from(brut[i])));
    }
    // 8 bits 4:2:0 : chemin NV12 inchangé.
    if let Some(v) = mire(&d, "h420.mp4", "640x360", 24, 0.25, &["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"]) {
        let (f, _) = premiere_image(&v, HwBackend::Aucun);
        assert_eq!(f.format, FrameFormat::Nv12);
        assert_eq!(f.data.len(), FrameFormat::Nv12.taille(640, 360));
    }
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn vecteurs_de_mouvement_d_un_carre_qui_se_deplace_vers_la_droite() {
    let d = dossier("mvs");
    let sortie = d.join("mv.mp4");
    let ok = ffmpeg(&[
        "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25", "-f", "lavfi", "-i", "color=c=gray:size=320x180:rate=25",
        "-filter_complex", "[1][0]overlay=x='10*n':y=40:eval=frame,crop=320:180:0:0", "-t", "1", "-c:v", "libx264", "-preset", "medium",
        "-bf", "0", "-g", "50", "-pix_fmt", "yuv420p",
    ]
    .iter()
    .copied()
    .chain([sortie.to_str().unwrap()])
    .collect::<Vec<_>>());
    if !ok {
        eprintln!("test sauté : ffmpeg ou libx264 absent");
        return;
    }
    // Sans l'option : pas de champ de mouvement.
    let mut d0 = VideoDecoder::open(&sortie, DecoderOptions { hw: HwBackend::Aucun, output: FrameFormat::Nv12, natif: true, ..Default::default() }).unwrap();
    assert!(d0.next_frame().unwrap().unwrap().mouvement.is_none());
    // Avec l'option (et un accélérateur demandé : ignoré).
    let opts = DecoderOptions { hw: HwBackend::Auto, output: FrameFormat::Nv12, natif: true, mouvement: true, ..Default::default() };
    let mut dec = VideoDecoder::open(&sortie, opts).unwrap();
    assert_eq!(dec.info().backend, HwBackend::Aucun);
    assert!(dec.info().mouvement);
    let (mut somme, mut compte, mut vues) = (0.0f32, 0u32, 0);
    while let Some(f) = dec.next_frame().unwrap() {
        let champ = f.mouvement.expect("champ de mouvement avec l'option");
        assert_eq!((champ.largeur, champ.hauteur), (40, 23));
        assert_eq!(champ.vecteurs.len(), 40 * 23 * 2);
        vues += 1;
        if vues > 1 {
            for c in champ.vecteurs.chunks_exact(2) {
                if c[0] != 0.0 || c[1] != 0.0 {
                    somme += c[0];
                    compte += 1;
                }
            }
        }
    }
    assert!(vues >= 20);
    assert!(compte > 100, "aucun vecteur non nul ({compte})");
    // Le contenu se déplace de 10 pixels vers la droite à chaque image.
    let moyenne = somme / compte as f32;
    assert!(moyenne > 3.0, "déplacement horizontal moyen {moyenne:.2} : mauvais sens ou vecteurs absents");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn rotation_et_proportions_du_conteneur() {
    let d = dossier("rot");
    let Some(base) = mire(&d, "base.mp4", "320x180", 25, 0.4, &["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-vf", "setsar=2/1"]) else {
        eprintln!("test sauté : ffmpeg ou libx264 absent");
        return;
    };
    let (_, info) = premiere_image(&base, HwBackend::Aucun);
    assert_eq!(info.rotation, 0);
    assert!((info.sar - 2.0).abs() < 1e-6, "sar {}", info.sar);
    let tourne = d.join("tourne.mp4");
    if ffmpeg(&["-display_rotation", "90", "-i", base.to_str().unwrap(), "-c", "copy", tourne.to_str().unwrap()]) {
        let (_, info) = premiere_image(&tourne, HwBackend::Aucun);
        assert_eq!(info.rotation, 90, "rotation lue dans la matrice d'affichage");
    } else {
        eprintln!("rotation non vérifiée : ffmpeg sans -display_rotation");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// Attend l'image à `t` (mode calé) et renvoie son horodatage.
fn pts_a(l: &mut Lecteur, t: f64) -> f64 {
    l.avancer_vers(t, Some(Duration::from_secs(10)));
    assert_eq!(l.erreur(), None);
    l.courante().and_then(|f| f.pts_secondes).expect("image")
}

#[test]
fn la_boucle_ne_demande_aucun_saut() {
    let d = dossier("boucle");
    let Some(v) = mire(&d, "boucle.mp4", "320x180", 24, 1.0, &["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-g", "12"]) else {
        eprintln!("test sauté : ffmpeg ou libx264 absent");
        return;
    };
    let mut l = Lecteur::ouvrir(v, HwBackend::Aucun);
    l.definir_boucle(true);
    // Lecture à 24 i/s sur 2,5 tours : la position revient à zéro, le fil a déjà repris.
    let duree = {
        pts_a(&mut l, 0.0);
        l.duree()
    };
    assert!(duree > 0.9, "durée {duree}");
    for i in 0..60 {
        let t = (i as f64 / 24.0) % duree;
        let pts = pts_a(&mut l, t);
        assert!((pts - t).abs() < 1.0 / 24.0 + 1e-3, "i = {i} : image {pts} pour la position {t}");
    }
    assert_eq!(l.sauts(), 0, "la boucle ne doit déclencher aucun seek");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn demarrage_decale_et_cadences_courantes() {
    let d = dossier("cadences");
    for fps in [24u32, 25, 30, 60] {
        let Some(v) = mire(&d, &format!("c{fps}.mp4"), "320x180", fps, 3.0, &["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-g", "30"]) else {
            eprintln!("test sauté : ffmpeg ou libx264 absent");
            return;
        };
        let mut l = Lecteur::ouvrir(v, HwBackend::Aucun);
        // Démarrage décalé : la première image demandée est à 2 s (saut direct, pas de décodage
        // depuis le début).
        let pts = pts_a(&mut l, 2.0);
        assert!((pts - 2.0).abs() < 1.0 / f64::from(fps) + 1e-3, "{fps} i/s : image {pts} pour 2,0");
        assert!((l.info().unwrap().fps - f64::from(fps)).abs() < 0.01);
        // Puis lecture continue : chaque image du fichier est montrée une fois.
        let mut vues = 0;
        for i in 0..(fps / 2) {
            let t = 2.0 + f64::from(i + 1) / f64::from(fps);
            if l.avancer_vers(t, Some(Duration::from_secs(10))) {
                vues += 1;
            }
        }
        assert_eq!(vues, fps / 2, "{fps} i/s : une image par pas");
        assert_eq!(l.sauts(), 1);
    }
    let _ = std::fs::remove_dir_all(d);
}
