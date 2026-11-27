//! Analyse d'un flux audio mono, hors du rendu : FFT fenêtrée (Hann), trois bandes, niveau RMS
//! et détection d'attaques par flux spectral à seuil adaptatif.
//!
//! Une mesure est produite tous les [`PAS`] échantillons, à partir d'une fenêtre glissante de
//! [`FENETRE`] échantillons. L'analyseur ne fait aucune entrée-sortie : il se teste sur des
//! signaux synthétiques (voir les tests en bas de ce fichier).

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

/// Taille de la fenêtre FFT, en échantillons.
pub const FENETRE: usize = 1024;
/// Pas entre deux mesures, en échantillons (environ 5 ms à 48 kHz).
pub const PAS: usize = 256;

/// Bornes des bandes en Hz : basses, médiums, aigus (l'aigu va jusqu'à 16 kHz ou Nyquist).
const BANDES_HZ: [(f32, f32); 3] = [(20.0, 250.0), (250.0, 2500.0), (2500.0, 16000.0)];

/// Plancher du gain automatique : en dessous, une bande n'est pas amplifiée davantage.
const PLANCHER_GAIN: f32 = 0.02;
/// Constante de temps du relâchement du gain automatique (secondes). Lent, donc doux.
const RELACHEMENT_GAIN_S: f32 = 2.0;
/// Constante de temps du déclin d'une attaque affichée (secondes).
const DECLIN_ATTAQUE_S: f32 = 0.15;
/// Délai minimal entre deux attaques d'une même bande (secondes).
const REFRACTAIRE_S: f32 = 0.08;
/// Poids de l'échantillon courant dans la moyenne et la variance adaptatives du flux.
const ALPHA_FLUX: f32 = 0.05;
/// Seuil adaptatif du flux : moyenne + K écarts-types, plus [`FLUX_MIN`].
const K_SEUIL: f32 = 2.5;
/// Flux minimal qui peut déclencher une attaque (évite les attaques sur le bruit de fond).
const FLUX_MIN: f32 = 0.2;
/// Compression logarithmique du spectre avant le calcul du flux : `ln(1 + C * |X|)`. Rend le
/// flux comparable entre un signal faible et un signal fort.
const COMPRESSION_LOG: f32 = 1000.0;

/// Une mesure de l'analyseur. Toutes les valeurs sont dans `0..=1`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mesure {
    /// Niveau par bande, normalisé par un gain automatique : basses, médiums, aigus.
    pub bandes: [f32; 3],
    /// Niveau RMS du signal sur le dernier pas.
    pub niveau: f32,
    /// Force de la dernière attaque par bande : 1 à l'attaque, puis déclin exponentiel.
    pub attaques: [f32; 3],
}

/// Analyseur d'un flux mono. Il garde l'état des bandes (gain, flux, attaques) d'un pas à l'autre.
pub struct Analyseur {
    fft: Arc<dyn RealToComplex<f32>>,
    /// Échantillons en attente d'un pas complet.
    attente: Vec<f32>,
    /// Dernières `FENETRE` échantillons.
    signal: Vec<f32>,
    /// Fenêtre de Hann.
    hann: Vec<f32>,
    /// Entrée de la FFT (fenêtrée) et sortie complexe.
    entree: Vec<f32>,
    spectre: Vec<Complex<f32>>,
    /// Magnitudes linéaires (échelle : amplitude d'un sinus, voir `traiter_pas`) et précédentes.
    mags: Vec<f32>,
    mags_prec: Vec<f32>,
    /// Bornes des bandes, en indices de bins `[debut, fin)`.
    bins: [(usize, usize); 3],
    /// Pic suivi par bande pour le gain automatique.
    pic: [f32; 3],
    /// Moyenne et variance adaptatives du flux, par bande.
    moyenne: [f32; 3],
    variance: [f32; 3],
    /// Temps écoulé depuis la dernière attaque, par bande (secondes).
    depuis_attaque: [f32; 3],
    /// Force des attaques affichées.
    attaques: [f32; 3],
    /// Facteurs de déclin par pas (gain, attaques) et durée d'un pas (secondes).
    decl_gain: f32,
    decl_attaque: f32,
    pas_s: f32,
    dernier: Mesure,
}

impl Analyseur {
    /// Analyseur pour un flux à `frequence` Hz.
    pub fn new(frequence: u32) -> Self {
        let frequence = frequence.max(1) as f32;
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(FENETRE);
        let entree = fft.make_input_vec();
        let spectre = fft.make_output_vec();
        let nb_bins = FENETRE / 2 + 1;
        let hz_par_bin = frequence / FENETRE as f32;
        let bins = BANDES_HZ.map(|(bas, haut)| {
            let debut = ((bas / hz_par_bin).round() as usize).clamp(1, nb_bins - 1);
            let fin = ((haut / hz_par_bin).round() as usize).clamp(debut + 1, nb_bins);
            (debut, fin)
        });
        let pas_s = PAS as f32 / frequence;
        Self {
            fft,
            attente: Vec::with_capacity(PAS),
            signal: vec![0.0; FENETRE],
            hann: (0..FENETRE)
                .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / FENETRE as f32).cos())
                .collect(),
            entree,
            spectre,
            mags: vec![0.0; nb_bins],
            mags_prec: vec![0.0; nb_bins],
            bins,
            pic: [0.0; 3],
            moyenne: [0.0; 3],
            variance: [0.0; 3],
            depuis_attaque: [REFRACTAIRE_S; 3],
            attaques: [0.0; 3],
            decl_gain: (-pas_s / RELACHEMENT_GAIN_S).exp(),
            decl_attaque: (-pas_s / DECLIN_ATTAQUE_S).exp(),
            pas_s,
            dernier: Mesure::default(),
        }
    }

    /// Ajoute des échantillons mono. Rend la dernière mesure produite par cet appel, s'il y en a.
    pub fn pousser(&mut self, echantillons: &[f32]) -> Option<Mesure> {
        let mut produite = None;
        for &e in echantillons {
            self.attente.push(e);
            if self.attente.len() == PAS {
                produite = Some(self.traiter_pas());
                self.attente.clear();
            }
        }
        produite
    }

    /// Dernière mesure produite (valeurs nulles avant le premier pas).
    pub fn mesure(&self) -> Mesure {
        self.dernier
    }

    fn traiter_pas(&mut self) -> Mesure {
        // Fenêtre glissante : on décale d'un pas et on ajoute les nouveaux échantillons.
        self.signal.copy_within(PAS.., 0);
        self.signal[FENETRE - PAS..].copy_from_slice(&self.attente);
        let niveau = (self.attente.iter().map(|x| x * x).sum::<f32>() / PAS as f32)
            .sqrt()
            .min(1.0);

        for ((e, s), w) in self.entree.iter_mut().zip(&self.signal).zip(&self.hann) {
            *e = s * w;
        }
        self.fft
            .process(&mut self.entree, &mut self.spectre)
            .expect("taille de FFT fixée à la construction");
        // Échelle : un sinus d'amplitude A donne une magnitude crête d'environ A / 2.
        let echelle = 2.0 / FENETRE as f32;
        for (m, c) in self.mags.iter_mut().zip(&self.spectre) {
            *m = c.norm() * echelle;
        }

        let mut niveaux = [0.0f32; 3];
        let mut flux = [0.0f32; 3];
        for (b, &(debut, fin)) in self.bins.iter().enumerate() {
            let mut energie = 0.0;
            for k in debut..fin {
                energie += self.mags[k] * self.mags[k];
                let avant = (COMPRESSION_LOG * self.mags_prec[k]).ln_1p();
                let apres = (COMPRESSION_LOG * self.mags[k]).ln_1p();
                flux[b] += (apres - avant).max(0.0);
            }
            niveaux[b] = energie.sqrt();
        }
        std::mem::swap(&mut self.mags, &mut self.mags_prec);

        let mut bandes = [0.0f32; 3];
        for b in 0..3 {
            // Gain automatique doux : le pic décroît lentement, puis la valeur est ramenée à 1.
            self.pic[b] = niveaux[b].max(self.pic[b] * self.decl_gain);
            bandes[b] = (niveaux[b] / self.pic[b].max(PLANCHER_GAIN)).clamp(0.0, 1.0);
        }

        let mut attaques = [0.0f32; 3];
        for b in 0..3 {
            self.depuis_attaque[b] += self.pas_s;
            self.attaques[b] *= self.decl_attaque;
            let ecart = self.variance[b].sqrt();
            let seuil = self.moyenne[b] + K_SEUIL * ecart + FLUX_MIN;
            if flux[b] > seuil && self.depuis_attaque[b] >= REFRACTAIRE_S {
                // 0,5 au seuil, 1 à deux fois le seuil et plus.
                let force = ((flux[b] - seuil) / seuil + 0.5).clamp(0.0, 1.0);
                self.attaques[b] = self.attaques[b].max(force);
                self.depuis_attaque[b] = 0.0;
            }
            let ecart_flux = flux[b] - self.moyenne[b];
            self.moyenne[b] += ALPHA_FLUX * ecart_flux;
            self.variance[b] =
                (1.0 - ALPHA_FLUX) * (self.variance[b] + ALPHA_FLUX * ecart_flux * ecart_flux);
            attaques[b] = self.attaques[b];
        }

        self.dernier = Mesure {
            bandes,
            niveau,
            attaques,
        };
        self.dernier
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    const SR: u32 = 48_000;

    /// `secondes` de sinus à `hz` et d'amplitude `amp`, analysées par pas ; rend la dernière mesure.
    fn sinus(a: &mut Analyseur, hz: f32, amp: f32, secondes: f32, depart: usize) -> Mesure {
        let n = (secondes * SR as f32) as usize;
        let signal: Vec<f32> = (0..n)
            .map(|i| amp * (2.0 * PI * hz * (depart + i) as f32 / SR as f32).sin())
            .collect();
        a.pousser(&signal).unwrap_or_else(|| a.mesure())
    }

    #[test]
    fn sinus_grave_remplit_les_basses() {
        let mut a = Analyseur::new(SR);
        let m = sinus(&mut a, 60.0, 0.5, 1.0, 0);
        assert!(m.bandes[0] > 0.9, "basses {:?}", m.bandes);
        assert!(
            m.bandes[1] < 0.2 && m.bandes[2] < 0.2,
            "médiums/aigus {:?}",
            m.bandes
        );
    }

    #[test]
    fn sinus_aigu_remplit_les_aigus() {
        let mut a = Analyseur::new(SR);
        let m = sinus(&mut a, 8000.0, 0.5, 1.0, 0);
        assert!(m.bandes[2] > 0.9, "aigus {:?}", m.bandes);
        assert!(m.bandes[0] < 0.2, "basses {:?}", m.bandes);
    }

    #[test]
    fn gain_automatique_remonte_un_signal_faible() {
        let mut a = Analyseur::new(SR);
        let m = sinus(&mut a, 60.0, 0.03, 1.0, 0);
        // Un sinus 30 fois plus faible que le précédent reste à un niveau élevé. Le seuil est
        // un peu sous 1 car la magnitude d'une bande fluctue légèrement d'un pas à l'autre.
        assert!(
            m.bandes[0] > 0.8,
            "un sinus faible doit être remonté : {:?}",
            m.bandes
        );
    }

    #[test]
    fn niveau_rms_d_un_sinus() {
        let mut a = Analyseur::new(SR);
        // RMS d'un sinus d'amplitude 0,5 : 0,5 / racine(2).
        let m = sinus(&mut a, 1000.0, 0.5, 0.5, 0);
        assert!((m.niveau - 0.3536).abs() < 0.02, "niveau {}", m.niveau);
    }

    #[test]
    fn silence_donne_zeros() {
        let mut a = Analyseur::new(SR);
        let m = a.pousser(&vec![0.0; PAS * 20]).unwrap();
        assert_eq!(m, Mesure::default());
    }

    #[test]
    fn sinus_permanent_ne_declenche_pas_d_attaque() {
        let mut a = Analyseur::new(SR);
        // Passé l'attaque de la mise en route (1 s), les attaques retombent à zéro.
        sinus(&mut a, 60.0, 0.5, 1.0, 0);
        let m = sinus(&mut a, 60.0, 0.5, 0.5, SR as usize);
        assert!(
            m.attaques.iter().all(|&x| x < 0.05),
            "attaques {:?}",
            m.attaques
        );
    }

    #[test]
    fn impulsion_declenche_les_trois_bandes() {
        let mut a = Analyseur::new(SR);
        a.pousser(&vec![0.0; SR as usize / 2]).unwrap();
        let mut impulsion = vec![0.0; PAS];
        impulsion[0] = 1.0;
        let mut max = [0.0f32; 3];
        let mut signal = impulsion;
        signal.extend(vec![0.0; SR as usize / 10]);
        for bloc in signal.chunks(PAS) {
            let m = a.pousser(bloc).unwrap();
            for b in 0..3 {
                max[b] = max[b].max(m.attaques[b]);
            }
        }
        assert!(max.iter().all(|&x| x > 0.5), "attaques max {max:?}");
    }

    #[test]
    fn debut_de_sinus_grave_declenche_les_basses_seulement() {
        let mut a = Analyseur::new(SR);
        a.pousser(&vec![0.0; SR as usize / 2]).unwrap();
        let mut max = [0.0f32; 3];
        // Fondu d'entrée de 50 ms : un sinus qui démarre brutalement contient de l'aigu réel
        // (transitoire), ce qui déclencherait aussi les aigus.
        let fondu = 0.05 * SR as f32;
        let signal: Vec<f32> = (0..SR as usize / 4)
            .map(|i| {
                let t = i as f32;
                let enveloppe = if t < fondu {
                    0.5 - 0.5 * (PI * t / fondu).cos()
                } else {
                    1.0
                };
                0.5 * enveloppe * (2.0 * PI * 60.0 * t / SR as f32).sin()
            })
            .collect();
        for bloc in signal.chunks(PAS) {
            let m = a.pousser(bloc).unwrap();
            for b in 0..3 {
                max[b] = max[b].max(m.attaques[b]);
            }
        }
        assert!(max[0] > 0.5, "attaque des basses attendue : {max:?}");
        assert!(max[2] < 0.05, "pas d'attaque des aigus : {max:?}");
    }
}
