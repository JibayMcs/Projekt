//! Lecteur de fichier audio : transport (lecture, position, boucle, vitesse) et analyse du son
//! du fichier, avec ou sans sortie audio.
//!
//! - Avec une sortie (cpal), le callback audio avance la position : c'est l'horloge, donc ce
//!   qu'on entend et ce qu'on mesure restent calés.
//! - Sans sortie (pas de carte son, Xvfb, périphérique introuvable ou perdu), une horloge
//!   interne avance la position avec le temps écoulé ([`LecteurFichier::mettre_a_jour`]).
//! - L'analyse ([`LecteurFichier::analyse`]) passe à l'[`Analyseur`] les échantillons situés
//!   entre la position précédente et la position courante : ce sont ceux qui viennent d'être
//!   joués, dans les deux cas.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};

use crate::analyse::{Analyseur, FENETRE, PAS};
use crate::decodage::{Piste, decoder};
use crate::service::Instantane;

/// État partagé avec le callback audio. Tout est atomique : le callback n'attend jamais.
struct Etat {
    /// Position en images de la piste (`f64` en bits), tenue par le callback.
    position: AtomicU64,
    /// Saut demandé (`f64` en bits ; `NAN` : aucun), consommé par le callback.
    saut: AtomicU64,
    lecture: AtomicBool,
    boucle: AtomicBool,
    vitesse: AtomicU32,
    volume: AtomicU32,
    muet: AtomicBool,
    /// Faux dès que le flux de sortie signale une erreur.
    sortie_vivante: AtomicBool,
}

impl Etat {
    fn new() -> Self {
        Self {
            position: AtomicU64::new(0f64.to_bits()),
            saut: AtomicU64::new(f64::NAN.to_bits()),
            lecture: AtomicBool::new(false),
            boucle: AtomicBool::new(false),
            vitesse: AtomicU32::new(1f32.to_bits()),
            volume: AtomicU32::new(1f32.to_bits()),
            muet: AtomicBool::new(false),
            sortie_vivante: AtomicBool::new(true),
        }
    }

    fn position(&self) -> f64 {
        let saut = f64::from_bits(self.saut.load(Ordering::Acquire));
        if saut.is_nan() { f64::from_bits(self.position.load(Ordering::Acquire)) } else { saut }
    }

    /// Prend le saut demandé, s'il y en a un, et le rend.
    fn prendre_saut(&self) -> Option<f64> {
        let s = f64::from_bits(self.saut.swap(f64::NAN.to_bits(), Ordering::AcqRel));
        (!s.is_nan()).then_some(s)
    }

    fn vitesse(&self) -> f32 {
        f32::from_bits(self.vitesse.load(Ordering::Relaxed))
    }

    fn gain(&self) -> f32 {
        if self.muet.load(Ordering::Relaxed) { 0.0 } else { f32::from_bits(self.volume.load(Ordering::Relaxed)) }
    }
}

/// Ramène `pos` dans la piste de `longueur` images : bouclée, ou `None` si la fin est atteinte.
fn normaliser(pos: f64, longueur: usize, boucle: bool) -> Option<f64> {
    let l = longueur as f64;
    if pos < l {
        Some(pos.max(0.0))
    } else if boucle && l > 0.0 {
        Some(pos % l)
    } else {
        None
    }
}

/// Image interpolée linéairement à la position `pos` (suivante bouclée si `boucle`).
fn echantillon(piste: &Piste, pos: f64, boucle: bool) -> [f32; 2] {
    let n = piste.images.len();
    let i = (pos as usize).min(n - 1);
    let suivante = if i + 1 < n { i + 1 } else if boucle { 0 } else { i };
    let f = (pos - i as f64) as f32;
    let (a, b) = (piste.images[i], piste.images[suivante]);
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
}

/// Un fichier audio chargé, joué ou non sur une sortie, et analysé.
pub struct LecteurFichier {
    piste: Arc<Piste>,
    etat: Arc<Etat>,
    flux: Option<cpal::Stream>,
    /// Pourquoi la sortie n'est pas ouverte (`None` : ouverte, ou jamais demandée).
    erreur_sortie: Option<String>,
    derniere_maj: Option<Instant>,
    /// Durée (s) écoulée à la dernière mise à jour, pour faire retomber l'analyse en pause.
    dt_recent: f64,
    analyseur: Analyseur,
    /// Prochaine image de la piste à passer à l'analyseur.
    pos_analyse: usize,
}

impl LecteurFichier {
    /// Décode `chemin` (mp3, wav, flac ou ogg). Aucune sortie n'est ouverte : voir [`Self::sortie`].
    pub fn ouvrir(chemin: &Path) -> Result<Self, String> {
        Ok(Self::depuis_piste(decoder(chemin)?))
    }

    /// Lecteur sur une piste déjà décodée (tests).
    pub fn depuis_piste(piste: Piste) -> Self {
        let analyseur = Analyseur::new(piste.frequence);
        Self {
            piste: Arc::new(piste),
            etat: Arc::new(Etat::new()),
            flux: None,
            erreur_sortie: None,
            derniere_maj: None,
            dt_recent: 0.0,
            analyseur,
            pos_analyse: 0,
        }
    }

    /// Durée du fichier (secondes).
    pub fn duree(&self) -> f64 {
        self.piste.duree()
    }

    pub fn frequence(&self) -> u32 {
        self.piste.frequence
    }

    /// Position de lecture (secondes), en tenant compte d'un saut en attente.
    pub fn position(&self) -> f64 {
        self.etat.position() / f64::from(self.piste.frequence)
    }

    /// Vrai pendant la lecture (faux en pause et une fois la fin atteinte sans boucle).
    pub fn lecture(&self) -> bool {
        self.etat.lecture.load(Ordering::Acquire)
    }

    /// Lance la lecture ; depuis la fin du fichier, elle repart du début.
    pub fn lire(&mut self) {
        if self.etat.position() >= self.piste.images.len() as f64 {
            self.etat.saut.store(0f64.to_bits(), Ordering::Release);
        }
        self.etat.lecture.store(true, Ordering::Release);
    }

    pub fn pause(&mut self) {
        self.etat.lecture.store(false, Ordering::Release);
    }

    /// Va à `secondes` (bornées au fichier).
    pub fn aller_a(&mut self, secondes: f64) {
        let images = (secondes * f64::from(self.piste.frequence)).clamp(0.0, self.piste.images.len() as f64);
        self.etat.saut.store(images.to_bits(), Ordering::Release);
    }

    pub fn set_boucle(&mut self, boucle: bool) {
        self.etat.boucle.store(boucle, Ordering::Relaxed);
    }

    /// Vitesse de lecture (1 = normale ; la hauteur suit, sans correction).
    pub fn set_vitesse(&mut self, vitesse: f32) {
        self.etat.vitesse.store(vitesse.clamp(0.0, 16.0).to_bits(), Ordering::Relaxed);
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.etat.volume.store(volume.clamp(0.0, 4.0).to_bits(), Ordering::Relaxed);
    }

    pub fn set_muet(&mut self, muet: bool) {
        self.etat.muet.store(muet, Ordering::Relaxed);
    }

    /// Ouvre (ou rouvre) la sortie audio sur `peripherique` (vide : sortie par défaut). En cas
    /// d'échec le lecteur continue sur son horloge interne et l'erreur est gardée.
    pub fn sortie(&mut self, peripherique: &str) -> Result<(), String> {
        self.flux = None;
        self.etat.sortie_vivante.store(true, Ordering::Release);
        match ouvrir_flux(peripherique, self.piste.clone(), self.etat.clone()) {
            Ok(flux) => {
                self.flux = Some(flux);
                self.erreur_sortie = None;
                Ok(())
            }
            Err(e) => {
                self.erreur_sortie = Some(e.clone());
                Err(e)
            }
        }
    }

    /// Ferme la sortie : la lecture continue sur l'horloge interne, sans son.
    pub fn fermer_sortie(&mut self) {
        self.flux = None;
        self.erreur_sortie = None;
    }

    /// Vrai si la position est avancée par une sortie audio (et non par l'horloge interne).
    pub fn sortie_ouverte(&self) -> bool {
        self.flux.is_some()
    }

    /// Raison pour laquelle la sortie n'est pas ouverte, si elle a été demandée et a échoué.
    pub fn erreur_sortie(&self) -> Option<&str> {
        self.erreur_sortie.as_deref()
    }

    /// Avance l'horloge interne du temps écoulé depuis le dernier appel (sans effet de position
    /// quand une sortie audio tient l'horloge).
    pub fn mettre_a_jour(&mut self, maintenant: Instant) {
        let dt = self.derniere_maj.map_or(0.0, |t| maintenant.saturating_duration_since(t).as_secs_f64());
        self.derniere_maj = Some(maintenant);
        self.avancer(dt);
    }

    /// Avance de `dt` secondes réelles. Sans sortie audio, c'est ce qui fait avancer la position.
    pub fn avancer(&mut self, dt: f64) {
        self.dt_recent = dt;
        if self.flux.is_some() && !self.etat.sortie_vivante.load(Ordering::Acquire) {
            // Flux perdu en route (périphérique débranché) : on bascule sur l'horloge interne.
            self.flux = None;
            self.erreur_sortie = Some("flux audio interrompu".into());
        }
        if self.flux.is_some() {
            return;
        }
        let e = &self.etat;
        let mut pos = e.prendre_saut().unwrap_or_else(|| f64::from_bits(e.position.load(Ordering::Acquire)));
        if e.lecture.load(Ordering::Acquire) {
            pos += dt * f64::from(e.vitesse()) * f64::from(self.piste.frequence);
            match normaliser(pos, self.piste.images.len(), e.boucle.load(Ordering::Relaxed)) {
                Some(p) => pos = p,
                None => {
                    pos = self.piste.images.len() as f64;
                    e.lecture.store(false, Ordering::Release);
                }
            }
        }
        e.position.store(pos.to_bits(), Ordering::Release);
    }

    /// Analyse du son qui vient d'être joué : bandes, niveau, attaques. Les échantillons passés
    /// à l'analyseur sont ceux entre le dernier appel et la position courante.
    pub fn analyse(&mut self) -> Instantane {
        let n = self.piste.images.len();
        let pos = (self.etat.position() as usize).min(n);
        let f = self.piste.frequence as usize;
        if pos < self.pos_analyse || pos - self.pos_analyse > f / 2 {
            // Saut (aller à, boucle) ou grand retard : on repart d'une fenêtre fraîche.
            self.analyseur = Analyseur::new(self.piste.frequence);
            self.pos_analyse = pos.saturating_sub(FENETRE);
        }
        let bloc: Vec<f32> = (self.pos_analyse..pos).map(|i| self.piste.mono(i)).collect();
        self.pos_analyse = pos;
        let mesure = if !bloc.is_empty() {
            self.analyseur.pousser(&bloc)
        } else if !self.lecture() {
            // En pause (ou fini) : du silence pour le temps écoulé, les attaques retombent.
            let zeros = ((self.dt_recent.min(0.1) * f as f64) as usize).max(PAS);
            self.analyseur.pousser(&vec![0.0; zeros])
        } else {
            None
        };
        Instantane::depuis_mesure(&mesure.unwrap_or_else(|| self.analyseur.mesure()))
    }
}

/// Phases du transport d'une piste à `position` secondes : `(beats, beat, bar, pulse)`.
///
/// - `beats` : position en noires, `(position - decalage) * bpm / 60` ;
/// - `beat` et `bar` : phases de 0 à 1 dans la noire et dans la mesure de `signature` noires ;
/// - `pulse` : 1 à chaque temps puis décroissance linéaire en `relache` secondes (de lecture à
///   la vitesse `vitesse`, comme le transport d'Ableton).
pub fn transport(
    position: f64,
    bpm: f64,
    decalage: f64,
    signature: f64,
    relache: f64,
    vitesse: f64,
) -> (f64, f32, f32, f32) {
    let beats = (position - decalage) * bpm / 60.0;
    let phase = beats.rem_euclid(1.0);
    let bar = (beats / signature.max(1.0)).rem_euclid(1.0);
    let tempo_reel = (bpm * vitesse).max(1e-3);
    let depuis = phase * 60.0 / tempo_reel;
    let pulse = if relache <= 0.0 { 0.0 } else { (1.0 - depuis / relache).clamp(0.0, 1.0) };
    (beats, phase as f32, bar as f32, pulse as f32)
}

fn nom_de(d: &cpal::Device) -> String {
    d.description().map(|desc| desc.name().to_string()).unwrap_or_default()
}

/// Noms des sorties audio de la machine (vide sans carte son).
pub fn sorties() -> Vec<String> {
    match cpal::default_host().output_devices() {
        Ok(it) => it.map(|d| nom_de(&d)).collect(),
        Err(_) => Vec::new(),
    }
}

fn ouvrir_flux(peripherique: &str, piste: Arc<Piste>, etat: Arc<Etat>) -> Result<cpal::Stream, String> {
    let hote = cpal::default_host();
    let appareil = if peripherique.is_empty() {
        hote.default_output_device().ok_or("aucune sortie audio par défaut")?
    } else {
        hote.output_devices()
            .map_err(|e| format!("liste des sorties audio impossible : {e}"))?
            .find(|d| nom_de(d) == peripherique)
            .ok_or_else(|| format!("sortie audio introuvable : {peripherique}"))?
    };
    let config = appareil.default_output_config().map_err(|e| format!("configuration de la sortie : {e}"))?;
    let frequence = config.sample_rate();
    let canaux = usize::from(config.channels()).max(1);
    let format = config.sample_format();
    let config: cpal::StreamConfig = config.into();
    let flux = match format {
        SampleFormat::F32 => construire::<f32>(&appareil, &config, canaux, frequence, piste, etat),
        SampleFormat::I16 => construire::<i16>(&appareil, &config, canaux, frequence, piste, etat),
        SampleFormat::U16 => construire::<u16>(&appareil, &config, canaux, frequence, piste, etat),
        SampleFormat::I32 => construire::<i32>(&appareil, &config, canaux, frequence, piste, etat),
        autre => Err(format!("format d'échantillon non géré : {autre:?}")),
    }?;
    flux.play().map_err(|e| format!("démarrage de la sortie impossible : {e}"))?;
    Ok(flux)
}

fn construire<T>(
    appareil: &cpal::Device,
    config: &cpal::StreamConfig,
    canaux: usize,
    frequence_sortie: u32,
    piste: Arc<Piste>,
    etat: Arc<Etat>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let etat_erreur = etat.clone();
    let donnees = move |sortie: &mut [T], _: &cpal::OutputCallbackInfo| {
        remplir(sortie, canaux, frequence_sortie, &piste, &etat);
    };
    let erreur = move |_: cpal::Error| etat_erreur.sortie_vivante.store(false, Ordering::Release);
    appareil
        .build_output_stream(config.clone(), donnees, erreur, None)
        .map_err(|e| format!("ouverture de la sortie audio impossible : {e}"))
}

/// Corps du callback audio : écrit le prochain bloc et avance la position.
fn remplir<T: SizedSample + FromSample<f32>>(
    sortie: &mut [T],
    canaux: usize,
    frequence_sortie: u32,
    piste: &Piste,
    etat: &Etat,
) {
    let mut pos = match etat.prendre_saut() {
        Some(s) => s,
        None => f64::from_bits(etat.position.load(Ordering::Acquire)),
    };
    let boucle = etat.boucle.load(Ordering::Relaxed);
    let pas = f64::from(etat.vitesse()) * f64::from(piste.frequence) / f64::from(frequence_sortie.max(1));
    let gain = etat.gain();
    let mut joue = etat.lecture.load(Ordering::Acquire);
    for trame in sortie.chunks_mut(canaux) {
        let [g, d] = if joue && pos < piste.images.len() as f64 {
            let e = echantillon(piste, pos, boucle);
            [e[0] * gain, e[1] * gain]
        } else {
            [0.0, 0.0]
        };
        if joue {
            pos += pas;
            match normaliser(pos, piste.images.len(), boucle) {
                Some(p) => pos = p,
                None => {
                    pos = piste.images.len() as f64;
                    joue = false;
                    etat.lecture.store(false, Ordering::Release);
                }
            }
        }
        for (k, s) in trame.iter_mut().enumerate() {
            let v = match (canaux, k) {
                (1, _) => 0.5 * (g + d),
                (_, 0) => g,
                (_, 1) => d,
                _ => 0.0,
            };
            *s = T::from_sample(v);
        }
    }
    // Un saut arrivé pendant ce bloc l'emporte sur la position calculée.
    if etat.saut.load(Ordering::Acquire) == f64::NAN.to_bits() {
        etat.position.store(pos.to_bits(), Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;
    use std::process::Command;

    const SR: u32 = 44_100;

    /// Piste de `secondes` : un clic (impulsion large de 5 ms) sur chaque temps à `bpm`, après
    /// `decalage` secondes de silence.
    fn clics(bpm: f32, decalage: f32, secondes: f32) -> Piste {
        let n = (secondes * SR as f32) as usize;
        let periode = 60.0 / bpm;
        let images = (0..n)
            .map(|i| {
                let t = i as f32 / SR as f32 - decalage;
                let dans = t >= 0.0 && (t % periode) < 0.005;
                let v = if dans { 0.8 * (2.0 * PI * 1000.0 * t).sin() } else { 0.0 };
                [v, v]
            })
            .collect();
        Piste { frequence: SR, images }
    }

    /// Instants (s) de montée des attaques (toutes bandes) en jouant le lecteur par pas de 10 ms.
    fn instants_attaques(l: &mut LecteurFichier, secondes: f64) -> Vec<f64> {
        let mut instants = Vec::new();
        let mut haut = false;
        l.lire();
        let mut t = 0.0;
        while t < secondes {
            l.avancer(0.01);
            t += 0.01;
            let i = l.analyse();
            let max = i.attaque_basses.max(i.attaque_mediums).max(i.attaque_aigus);
            if max > 0.5 && !haut {
                instants.push(l.position());
            }
            haut = max > 0.3;
        }
        instants
    }

    #[test]
    fn horloge_interne_avance_boucle_et_s_arrete() {
        let mut l = LecteurFichier::depuis_piste(clics(120.0, 0.0, 2.0));
        assert!(!l.sortie_ouverte());
        l.avancer(0.5);
        assert_eq!(l.position(), 0.0, "en pause, la position ne bouge pas");
        l.lire();
        l.avancer(0.5);
        assert!((l.position() - 0.5).abs() < 1e-6);
        l.set_vitesse(2.0);
        l.avancer(0.5);
        assert!((l.position() - 1.5).abs() < 1e-6);
        l.avancer(0.5);
        assert!(!l.lecture(), "fin atteinte sans boucle");
        assert!((l.position() - 2.0).abs() < 1e-6);
        l.lire();
        assert!(l.position().abs() < 1e-6, "relancée depuis la fin : repart du début");
        l.set_boucle(true);
        l.set_vitesse(1.0);
        l.avancer(2.5);
        assert!(l.lecture());
        assert!((l.position() - 0.5).abs() < 1e-3, "{}", l.position());
        l.aller_a(1.25);
        assert!((l.position() - 1.25).abs() < 1e-6, "saut visible tout de suite");
        l.avancer(0.25);
        assert!((l.position() - 1.5).abs() < 1e-6);
        l.aller_a(99.0);
        assert!((l.position() - 2.0).abs() < 1e-6, "borné à la durée");
    }

    #[test]
    fn transport_beats_phases_et_pulse() {
        // 120 bpm, départ du premier temps à 0,25 s, position 1,5 s : 1,25 s * 2 = 2,5 noires.
        let (beats, beat, bar, pulse) = transport(1.5, 120.0, 0.25, 4.0, 0.5, 1.0);
        assert!((beats - 2.5).abs() < 1e-9);
        assert!((beat - 0.5).abs() < 1e-6);
        assert!((bar - 0.625).abs() < 1e-6);
        // 0,25 s depuis le temps, relâche 0,5 s.
        assert!((pulse - 0.5).abs() < 1e-6);
        // Sur un temps : pulse à 1 ; vitesse double : la décroissance va deux fois plus vite.
        assert!((transport(0.5, 120.0, 0.0, 4.0, 0.5, 1.0).3 - 1.0).abs() < 1e-6);
        assert!((transport(0.625, 120.0, 0.0, 4.0, 0.5, 2.0).3 - 0.875).abs() < 1e-6);
        // Avant le décalage : beats négatifs, phases restent dans 0..1.
        let (b, p, m, _) = transport(0.0, 120.0, 0.25, 4.0, 0.5, 1.0);
        assert!(b < 0.0 && (0.0..1.0).contains(&p) && (0.0..1.0).contains(&m));
    }

    #[test]
    fn attaques_aux_temps_d_une_piste_a_120_bpm() {
        let mut l = LecteurFichier::depuis_piste(clics(120.0, 0.0, 3.2));
        let instants = instants_attaques(&mut l, 3.1);
        // Un clic toutes les 0,5 s : à 0 (peut-être manqué, analyseur vide), 0,5, 1, 1,5...
        let attendus = [0.5, 1.0, 1.5, 2.0, 2.5, 3.0];
        for a in attendus {
            assert!(instants.iter().any(|t| (t - a).abs() < 0.04), "attaque attendue à {a} s : {instants:?}");
        }
        assert!(instants.iter().all(|t| (t % 0.5).min(0.5 - t % 0.5) < 0.04), "attaque hors temps : {instants:?}");
    }

    #[test]
    fn analyse_suit_le_son_et_retombe_en_pause() {
        let n = SR as usize;
        let images = (0..n).map(|i| [0.5 * (2.0 * PI * 60.0 * i as f32 / SR as f32).sin(); 2]).collect();
        let mut l = LecteurFichier::depuis_piste(Piste { frequence: SR, images });
        l.lire();
        for _ in 0..50 {
            l.avancer(0.01);
            l.analyse();
        }
        let i = l.analyse();
        assert!(i.basses > 0.9 && i.mediums < 0.2 && i.aigus < 0.2, "{i:?}");
        assert!(i.niveau > 0.3, "niveau {}", i.niveau);
        // Pause : plus de nouvel échantillon, le niveau retombe à zéro.
        l.pause();
        let mut dernier = i;
        for _ in 0..30 {
            l.avancer(0.02);
            dernier = l.analyse();
        }
        assert!(dernier.niveau < 0.05 && dernier.basses < 0.2, "{dernier:?}");
    }

    /// Fichier généré par ffmpeg (sans ffmpeg, le test est sauté). Rend `None` si ffmpeg manque.
    fn generer(nom: &str, filtre: &str, duree: f32) -> Option<std::path::PathBuf> {
        let dossier = std::env::temp_dir().join(format!("projekt-audio-tests-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).ok()?;
        let chemin = dossier.join(nom);
        let ok = Command::new("ffmpeg")
            .args(["-y", "-v", "error", "-f", "lavfi", "-i", filtre, "-t", &duree.to_string()])
            .args(["-ar", "44100", "-ac", "2"])
            .arg(&chemin)
            .status()
            .ok()?
            .success();
        ok.then_some(chemin)
    }

    /// Clics à 120 bpm : un souffle de 1 kHz de 5 ms toutes les 0,5 s, silence entre.
    const CLICS_120: &str = "aevalsrc='0.8*sin(2*PI*1000*t)*lt(mod(t,0.5),0.005)':s=44100:d=3";

    fn verifier_clics(nom: &str) {
        let Some(chemin) = generer(nom, CLICS_120, 3.0) else {
            eprintln!("test sauté : ffmpeg indisponible");
            return;
        };
        let piste = decoder(&chemin).unwrap_or_else(|e| panic!("{nom} : {e}"));
        assert_eq!(piste.frequence, 44_100, "{nom}");
        assert!((piste.duree() - 3.0).abs() < 0.1, "{nom} : durée {}", piste.duree());
        let mut l = LecteurFichier::depuis_piste(piste);
        let instants = instants_attaques(&mut l, 2.9);
        for a in [0.5, 1.0, 1.5, 2.0, 2.5] {
            assert!(instants.iter().any(|t| (t - a).abs() < 0.06), "{nom} : attaque attendue à {a} s : {instants:?}");
        }
        std::fs::remove_file(chemin).ok();
    }

    #[test]
    fn wav_genere_par_ffmpeg() {
        verifier_clics("clics.wav");
    }

    #[test]
    fn mp3_genere_par_ffmpeg() {
        verifier_clics("clics.mp3");
    }

    #[test]
    fn flac_et_ogg_generes_par_ffmpeg_sont_decodes() {
        for nom in ["sinus.flac", "sinus.ogg"] {
            let Some(chemin) = generer(nom, "sine=frequency=440:duration=1", 1.0) else {
                eprintln!("test sauté : ffmpeg indisponible ou sans encodeur pour {nom}");
                continue;
            };
            let piste = decoder(&chemin).unwrap_or_else(|e| panic!("{nom} : {e}"));
            assert!((piste.duree() - 1.0).abs() < 0.1, "{nom}");
            std::fs::remove_file(chemin).ok();
        }
    }

    #[test]
    fn fichier_absent_ou_illisible_donne_une_erreur() {
        assert!(decoder(Path::new("/projekt/absent.mp3")).is_err());
        let dossier = std::env::temp_dir().join(format!("projekt-audio-faux-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let faux = dossier.join("faux.mp3");
        std::fs::write(&faux, b"ceci n'est pas de l'audio").unwrap();
        assert!(decoder(&faux).is_err());
        std::fs::remove_file(faux).ok();
    }

    #[test]
    fn sortie_introuvable_garde_l_horloge_interne() {
        let mut l = LecteurFichier::depuis_piste(clics(120.0, 0.0, 1.0));
        assert!(l.sortie("projekt-test-sortie-absente").is_err());
        assert!(l.erreur_sortie().is_some());
        l.lire();
        l.avancer(0.25);
        assert!((l.position() - 0.25).abs() < 1e-6);
    }
}
