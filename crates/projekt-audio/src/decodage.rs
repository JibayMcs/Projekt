//! Décodage d'un fichier audio (mp3, wav, flac, ogg) en mémoire, en Rust pur (symphonia) : aucune
//! bibliothèque système, donc la compilation croisée vers Windows n'a rien de plus à fournir.

use std::fs::File;
use std::path::Path;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Un fichier décodé : images stéréo en flottants, à la fréquence du fichier.
pub struct Piste {
    pub frequence: u32,
    /// Une image = (gauche, droite). Un fichier mono est dupliqué sur les deux voies, un fichier à
    /// plus de deux voies garde ses deux premières.
    pub images: Vec<[f32; 2]>,
}

impl Piste {
    /// Durée en secondes.
    pub fn duree(&self) -> f64 {
        self.images.len() as f64 / f64::from(self.frequence.max(1))
    }

    /// Image `i` mixée en mono (pour l'analyse).
    pub fn mono(&self, i: usize) -> f32 {
        self.images.get(i).map_or(0.0, |[g, d]| 0.5 * (g + d))
    }
}

/// Décode tout le fichier. Les erreurs sont des messages en français, prêts à être affichés.
pub fn decoder(chemin: &Path) -> Result<Piste, String> {
    let fichier = File::open(chemin).map_err(|e| format!("lecture de {} impossible : {e}", chemin.display()))?;
    let flux = MediaSourceStream::new(Box::new(fichier), Default::default());
    let mut indice = Hint::new();
    if let Some(ext) = chemin.extension().and_then(|e| e.to_str()) {
        indice.with_extension(ext);
    }
    let format_opts = FormatOptions { enable_gapless: true, ..Default::default() };
    let sonde = symphonia::default::get_probe()
        .format(&indice, flux, &format_opts, &MetadataOptions::default())
        .map_err(|e| format!("format audio non reconnu ({e})"))?;
    let mut format = sonde.format;
    let piste = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("aucune piste audio dans le fichier")?;
    let id = piste.id;
    let mut decodeur = symphonia::default::get_codecs()
        .make(&piste.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("codec audio non géré ({e})"))?;

    let mut frequence = piste.codec_params.sample_rate.unwrap_or(0);
    let mut images: Vec<[f32; 2]> = Vec::new();
    let mut tampon: Option<SampleBuffer<f32>> = None;
    loop {
        let paquet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Error::ResetRequired) => break,
            Err(e) => return Err(format!("décodage interrompu : {e}")),
        };
        if paquet.track_id() != id {
            continue;
        }
        let decode = match decodeur.decode(&paquet) {
            Ok(d) => d,
            // Paquet corrompu : on le saute, le reste du fichier reste lisible.
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(format!("décodage impossible : {e}")),
        };
        let spec = *decode.spec();
        frequence = spec.rate;
        let canaux = spec.channels.count().max(1);
        let capacite = decode.capacity() as u64;
        if tampon.as_ref().is_none_or(|t| (t.capacity() as u64) < capacite * canaux as u64) {
            tampon = Some(SampleBuffer::<f32>::new(capacite, spec));
        }
        let t = tampon.as_mut().expect("tampon créé juste au-dessus");
        t.copy_interleaved_ref(decode);
        for c in t.samples().chunks_exact(canaux) {
            images.push(if canaux == 1 { [c[0], c[0]] } else { [c[0], c[1]] });
        }
    }
    if images.is_empty() || frequence == 0 {
        return Err("le fichier ne contient aucun échantillon audio".into());
    }
    Ok(Piste { frequence, images })
}
