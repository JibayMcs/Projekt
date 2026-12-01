//! Modes d'aperçu des nœuds, épinglage par nœud et pause de l'animation.
//!
//! Le moteur n'évalue que ce dont quelqu'un a besoin. [`besoins`] dit, pour une image, quels
//! nœuds évaluer : les sorties (le moteur y ajoute leurs dépendances), la visionneuse, les
//! aperçus animés par le mode, les aperçus épinglés et les aperçus encore vides. Un aperçu qui
//! n'est pas animé garde sa dernière image. La pause gèle le temps du projet ([`Horloge`]) : les
//! nœuds temporels ne changent plus, la sortie reste affichée.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use projekt_graph::NodeId;

/// Mode d'aperçu des nœuds de l'éditeur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModeApercu {
    /// Tous les nœuds sont évalués à chaque image, toutes les miniatures sont animées.
    Tous,
    /// Seules les sorties (et la visionneuse) sont rendues en continu ; les miniatures restent figées.
    Sortie,
    /// La miniature d'un nœud s'anime quand la souris le survole ou qu'il est sélectionné.
    #[default]
    Survol,
    /// Les aperçus sont figés ; seules les sorties restent rendues (projecteur).
    Fige,
}

impl ModeApercu {
    /// Tous les modes, dans l'ordre de la barre d'outils.
    pub const TOUS: [ModeApercu; 4] = [ModeApercu::Tous, ModeApercu::Sortie, ModeApercu::Survol, ModeApercu::Fige];

    /// Nom stable (configuration, outil MCP, variable `PROJEKT_APERCU`).
    pub fn nom(self) -> &'static str {
        match self {
            ModeApercu::Tous => "tous",
            ModeApercu::Sortie => "sortie",
            ModeApercu::Survol => "survol",
            ModeApercu::Fige => "fige",
        }
    }

    /// Mode désigné par son nom (sans tenir compte de la casse ni des espaces).
    pub fn depuis_nom(nom: &str) -> Option<Self> {
        let nom = nom.trim().to_ascii_lowercase();
        Self::TOUS.into_iter().find(|m| m.nom() == nom)
    }

    /// Noms des modes, pour les messages d'erreur.
    pub fn noms() -> String {
        Self::TOUS.iter().map(|m| m.nom()).collect::<Vec<_>>().join(", ")
    }

    /// Libellé de la barre d'outils.
    pub fn libelle(self) -> &'static str {
        match self {
            ModeApercu::Tous => "Tous en temps réel",
            ModeApercu::Sortie => "Sortie seule",
            ModeApercu::Survol => "Au survol",
            ModeApercu::Fige => "Figés",
        }
    }

    /// Explication affichée au survol du bouton.
    pub fn description(self) -> &'static str {
        match self {
            ModeApercu::Tous => "Tous les nœuds sont calculés et toutes les miniatures sont animées. Le plus coûteux.",
            ModeApercu::Sortie => {
                "Seules les sorties et la visionneuse sont calculées en continu. Les miniatures restent figées sur leur dernière image."
            }
            ModeApercu::Survol => "La miniature d'un nœud s'anime quand la souris le survole ou qu'il est sélectionné.",
            ModeApercu::Fige => "Les miniatures sont figées. Seules les sorties sont calculées (projecteur).",
        }
    }
}

/// Temps du projet, mis en pause à volonté. Le temps ne compte pas pendant la pause : à la
/// reprise, il repart du point où il s'était arrêté.
#[derive(Debug, Clone, Copy)]
pub struct Horloge {
    debut: Instant,
    /// Durée cumulée des pauses terminées.
    decalage: Duration,
    /// Début de la pause en cours, s'il y en a une.
    gele: Option<Instant>,
}

impl Horloge {
    pub fn nouvelle(maintenant: Instant) -> Self {
        Self { debut: maintenant, decalage: Duration::ZERO, gele: None }
    }

    /// Temps du projet, en secondes, à l'instant `maintenant`.
    pub fn temps(&self, maintenant: Instant) -> f32 {
        let fin = self.gele.unwrap_or(maintenant);
        fin.saturating_duration_since(self.debut).saturating_sub(self.decalage).as_secs_f32()
    }

    pub fn en_pause(&self) -> bool {
        self.gele.is_some()
    }

    /// Met en pause (`pause` vrai) ou reprend (faux). Sans effet si l'état est déjà celui-là.
    pub fn fixer_pause(&mut self, pause: bool, maintenant: Instant) {
        match (pause, self.gele) {
            (true, None) => self.gele = Some(maintenant),
            (false, Some(debut_pause)) => {
                self.decalage += maintenant.saturating_duration_since(debut_pause);
                self.gele = None;
            }
            _ => {}
        }
    }

    /// Inverse la pause ; renvoie le nouvel état (vrai : en pause).
    pub fn basculer(&mut self, maintenant: Instant) -> bool {
        let pause = !self.en_pause();
        self.fixer_pause(pause, maintenant);
        pause
    }
}

/// Réglages des aperçus, partagés avec le serveur MCP.
#[derive(Debug, Clone, Copy)]
pub struct ReglagesApercu {
    pub mode: ModeApercu,
    pub horloge: Horloge,
}

/// Ce qui se passe dans l'éditeur à l'image en cours, relevé par l'application.
pub struct Situation<'a> {
    pub mode: ModeApercu,
    /// Tous les nœuds du projet.
    pub tous: &'a [NodeId],
    /// Nœuds `output.screen`, à tous les niveaux.
    pub sorties: &'a [NodeId],
    /// Aperçus visibles dans l'éditeur (la sélection incluse).
    pub visibles: &'a [NodeId],
    /// Nœuds visibles qui produisent une texture mais n'en ont pas encore (premier calcul).
    pub sans_image: &'a [NodeId],
    /// Nœuds sélectionnés ; le dernier alimente la visionneuse.
    pub selection: &'a [NodeId],
    /// Nœud survolé par la souris dans l'éditeur.
    pub survol: Option<NodeId>,
    /// Aperçus épinglés en temps réel.
    pub epingles: &'a BTreeSet<NodeId>,
}

/// Nœuds à calculer pour l'image.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Besoins {
    /// Calculés à chaque image.
    pub continu: BTreeSet<NodeId>,
    /// Aperçus animés : calculés et rafraîchis à cadence limitée (voir `PERIODE_APERCUS`).
    /// Les miniatures hors de cet ensemble restent figées.
    pub animes: BTreeSet<NodeId>,
}

/// Nœuds à évaluer pour l'image, selon le mode et l'interaction.
pub fn besoins(s: &Situation) -> Besoins {
    let sorties = s.sorties.iter().copied();
    let sans_image = s.sans_image.iter().copied();
    let epingles = s.epingles.iter().copied();
    let selection = s.selection.iter().copied();
    let (continu, animes): (BTreeSet<NodeId>, BTreeSet<NodeId>) = match s.mode {
        ModeApercu::Tous => (s.tous.iter().copied().collect(), s.visibles.iter().copied().collect()),
        ModeApercu::Sortie => {
            let continu = sorties.clone().chain(sans_image.clone()).chain(selection.clone().last()).collect();
            let animes = sorties.chain(sans_image).chain(epingles).collect();
            (continu, animes)
        }
        ModeApercu::Survol => {
            let continu = sorties.clone().chain(sans_image.clone()).collect();
            let animes = sorties
                .chain(sans_image)
                .chain(epingles)
                .chain(s.survol)
                .chain(selection)
                .collect();
            (continu, animes)
        }
        ModeApercu::Fige => {
            let continu = sorties.clone().chain(sans_image.clone()).collect();
            let animes = sorties.chain(sans_image).chain(epingles).collect();
            (continu, animes)
        }
    };
    Besoins { continu, animes }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u64) -> NodeId {
        NodeId(n)
    }

    /// Données d'une situation de test : nœuds 1 et 2 en sorties, 3, 4 et 5 visibles, 5 sélectionné,
    /// 4 survolé, 6 hors de vue.
    struct Donnees {
        tous: Vec<NodeId>,
        sorties: Vec<NodeId>,
        visibles: Vec<NodeId>,
        sans_image: Vec<NodeId>,
        selection: Vec<NodeId>,
        epingles: BTreeSet<NodeId>,
    }

    impl Donnees {
        fn standard(epingles: &[u64]) -> Self {
            Self {
                tous: [1, 2, 3, 4, 5, 6].map(id).to_vec(),
                sorties: vec![id(1), id(2)],
                visibles: vec![id(3), id(4), id(5)],
                sans_image: vec![],
                selection: vec![id(5)],
                epingles: ensemble(epingles),
            }
        }

        fn situation(&self, mode: ModeApercu) -> Situation<'_> {
            Situation {
                mode,
                tous: &self.tous,
                sorties: &self.sorties,
                visibles: &self.visibles,
                sans_image: &self.sans_image,
                selection: &self.selection,
                survol: Some(id(4)),
                epingles: &self.epingles,
            }
        }
    }

    fn ensemble(v: &[u64]) -> BTreeSet<NodeId> {
        v.iter().map(|n| id(*n)).collect()
    }

    #[test]
    fn les_modes_se_lisent_par_leur_nom() {
        for m in ModeApercu::TOUS {
            assert_eq!(ModeApercu::depuis_nom(m.nom()), Some(m));
        }
        assert_eq!(ModeApercu::depuis_nom(" Survol "), Some(ModeApercu::Survol));
        assert_eq!(ModeApercu::depuis_nom("rapide"), None);
        assert_eq!(ModeApercu::default(), ModeApercu::Survol);
    }

    #[test]
    fn tous_evalue_tout_et_anime_les_visibles() {
        let d = Donnees::standard(&[]);
        let b = besoins(&d.situation(ModeApercu::Tous));
        assert_eq!(b.continu, ensemble(&[1, 2, 3, 4, 5, 6]));
        assert_eq!(b.animes, ensemble(&[3, 4, 5]));
    }

    #[test]
    fn sortie_seule_ne_calcule_que_sorties_et_visionneuse() {
        let d = Donnees::standard(&[]);
        let b = besoins(&d.situation(ModeApercu::Sortie));
        assert_eq!(b.continu, ensemble(&[1, 2, 5]), "sorties et visionneuse (dernier sélectionné)");
        assert_eq!(b.animes, ensemble(&[1, 2]), "les miniatures restent figées sauf les sorties");
    }

    #[test]
    fn survol_anime_survol_et_selection() {
        let d = Donnees::standard(&[]);
        let b = besoins(&d.situation(ModeApercu::Survol));
        assert_eq!(b.continu, ensemble(&[1, 2]));
        assert_eq!(b.animes, ensemble(&[1, 2, 4, 5]), "survolé et sélectionné, pas les autres visibles");
    }

    #[test]
    fn fige_ne_garde_que_les_sorties() {
        let d = Donnees::standard(&[]);
        let b = besoins(&d.situation(ModeApercu::Fige));
        assert_eq!(b.continu, ensemble(&[1, 2]));
        assert_eq!(b.animes, ensemble(&[1, 2]));
    }

    #[test]
    fn un_noeud_epingle_reste_anime_hors_de_vue() {
        let d = Donnees::standard(&[6]);
        for mode in [ModeApercu::Sortie, ModeApercu::Survol, ModeApercu::Fige] {
            let b = besoins(&d.situation(mode));
            assert!(b.animes.contains(&id(6)), "{mode:?} : l'épinglé est animé");
            assert!(!b.continu.contains(&id(6)), "{mode:?} : l'épinglé n'est pas calculé à chaque image");
        }
    }

    #[test]
    fn un_apercu_vide_est_calcule_meme_fige() {
        let mut d = Donnees::standard(&[]);
        d.sans_image = vec![id(3)];
        let b = besoins(&d.situation(ModeApercu::Fige));
        assert!(b.continu.contains(&id(3)));
        assert!(b.animes.contains(&id(3)));
    }

    #[test]
    fn l_horloge_ne_compte_pas_la_pause() {
        let t0 = Instant::now();
        let mut h = Horloge::nouvelle(t0);
        let s = Duration::from_secs;
        assert!((h.temps(t0 + s(2)) - 2.0).abs() < 1e-3);
        h.fixer_pause(true, t0 + s(2));
        assert!(h.en_pause());
        assert!((h.temps(t0 + s(10)) - 2.0).abs() < 1e-3, "figé pendant la pause");
        h.fixer_pause(false, t0 + s(10));
        assert!((h.temps(t0 + s(11)) - 3.0).abs() < 1e-3, "reprend là où il s'était arrêté");
        assert!(h.basculer(t0 + s(11)));
        assert!(!h.basculer(t0 + s(12)));
    }
}
