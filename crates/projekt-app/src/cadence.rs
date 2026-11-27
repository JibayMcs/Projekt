//! Limite de cadence de rendu : moteur et sorties (une image est évaluée et présentée au plus
//! à la cadence choisie). Réglage mémorisé dans le dossier de configuration (`cadence.txt`).
//!
//! - `Illimitee` : aucune attente, présentation sans synchronisation verticale (`AutoNoVsync`).
//!   Sert à mesurer le coût réel d'une image.
//! - `30`, `60`, `120` : le graphe n'est réévalué qu'une fois toutes les 1/N s (l'interface peut
//!   se redessiner plus souvent, sur un événement d'entrée : la sortie garde alors sa dernière
//!   image), présentation synchronisée sur l'écran.
//! - `Synchro` : une image par rafraîchissement de l'écran (`AutoVsync`), comportement par défaut.

use std::time::{Duration, Instant};

use eframe::egui_wgpu::SurfaceConfig;
use eframe::wgpu::PresentMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limite {
    Illimitee,
    I30,
    I60,
    I120,
    Synchro,
}

impl Limite {
    pub const TOUTES: [Limite; 5] = [Limite::Illimitee, Limite::I30, Limite::I60, Limite::I120, Limite::Synchro];

    /// Texte de l'interface.
    pub fn libelle(self) -> &'static str {
        match self {
            Limite::Illimitee => "Illimitée",
            Limite::I30 => "30 i/s",
            Limite::I60 => "60 i/s",
            Limite::I120 => "120 i/s",
            Limite::Synchro => "Synchro écran",
        }
    }

    /// Clé du fichier de configuration.
    pub fn cle(self) -> &'static str {
        match self {
            Limite::Illimitee => "illimitee",
            Limite::I30 => "30",
            Limite::I60 => "60",
            Limite::I120 => "120",
            Limite::Synchro => "synchro",
        }
    }

    /// Lit une clé mémorisée ; `None` si elle est inconnue (fichier altéré, autre version).
    pub fn depuis_cle(cle: &str) -> Option<Limite> {
        Limite::TOUTES.into_iter().find(|l| l.cle() == cle.trim())
    }

    /// Période minimale entre deux images, `None` si la cadence n'est pas limitée par Projekt.
    pub fn periode(self) -> Option<Duration> {
        match self {
            Limite::I30 => Some(Duration::from_secs_f64(1.0 / 30.0)),
            Limite::I60 => Some(Duration::from_secs_f64(1.0 / 60.0)),
            Limite::I120 => Some(Duration::from_secs_f64(1.0 / 120.0)),
            Limite::Illimitee | Limite::Synchro => None,
        }
    }

    /// Vraie borne de cadence : le graphe est réévalué si la période est écoulée depuis la
    /// dernière évaluation (toujours sans limite : `Illimitee`, `Synchro`).
    pub fn doit_evaluer(self, maintenant: Instant, derniere_evaluation: Instant) -> bool {
        self.periode().is_none_or(|p| maintenant.saturating_duration_since(derniere_evaluation) >= p)
    }

    /// Mode de présentation de la surface principale.
    pub fn presentation(self) -> PresentMode {
        match self {
            Limite::Illimitee => PresentMode::AutoNoVsync,
            _ => PresentMode::AutoVsync,
        }
    }

    /// Configuration de surface à appliquer (au lancement, puis à chaque changement).
    pub fn surface(self) -> SurfaceConfig {
        SurfaceConfig { present_mode: self.presentation(), desired_maximum_frame_latency: Some(1) }
    }
}

impl Default for Limite {
    fn default() -> Self {
        Limite::Synchro
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_cles_se_relisent() {
        for l in Limite::TOUTES {
            assert_eq!(Limite::depuis_cle(l.cle()), Some(l));
        }
        assert_eq!(Limite::depuis_cle(" 60\n"), Some(Limite::I60));
        assert_eq!(Limite::depuis_cle("42"), None);
    }

    #[test]
    fn la_periode_suit_la_cadence() {
        assert_eq!(Limite::Illimitee.periode(), None);
        assert_eq!(Limite::Synchro.periode(), None);
        let p = Limite::I60.periode().unwrap().as_secs_f64();
        assert!((p - 1.0 / 60.0).abs() < 1e-9);
        assert!(Limite::I30.periode().unwrap() > Limite::I120.periode().unwrap());
    }

    #[test]
    fn la_borne_n_evalue_qu_une_fois_par_periode() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        // 30 i/s : période de 33,3 ms.
        assert!(!Limite::I30.doit_evaluer(t0, t0), "juste après une évaluation");
        assert!(!Limite::I30.doit_evaluer(ms(33), t0), "avant la fin de la période");
        assert!(Limite::I30.doit_evaluer(ms(34), t0), "période écoulée");
        assert!(Limite::I120.doit_evaluer(ms(9), t0));
        assert!(!Limite::I60.doit_evaluer(ms(16), t0));
        // Horloge en arrière (dernière évaluation dans le futur) : pas d'évaluation, pas de panique.
        assert!(!Limite::I60.doit_evaluer(t0, ms(100)));
        // Sans limite : toujours.
        for l in [Limite::Illimitee, Limite::Synchro] {
            assert!(l.doit_evaluer(t0, t0));
            assert!(l.doit_evaluer(t0, ms(100)));
        }
    }

    #[test]
    fn illimitee_ne_se_synchronise_pas_sur_l_ecran() {
        assert_eq!(Limite::Illimitee.presentation(), PresentMode::AutoNoVsync);
        assert_eq!(Limite::I30.presentation(), PresentMode::AutoVsync);
        assert_eq!(Limite::default(), Limite::Synchro);
    }
}
