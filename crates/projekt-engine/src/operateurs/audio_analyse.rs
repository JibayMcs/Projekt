//! `audio.analysis` : canaux d'une entrée audio (voir `projekt_audio`). Canaux : `basses`,
//! `mediums`, `aigus`, `niveau`, `attaque_basses`, `attaque_mediums`, `attaque_aigus`.
//!
//! Deux sources, au choix du paramètre `source` :
//! - `Périphérique` (défaut, projets existants) : l'entrée n'est ouverte qu'à la première
//!   évaluation d'un nœud de ce type : sans nœud, aucun micro n'est ouvert. Elle est partagée
//!   entre les nœuds qui demandent le même périphérique. Sans périphérique utilisable (absent,
//!   refusé, introuvable), le nœud signale l'erreur sur son panneau et réessaie d'ouvrir l'entrée
//!   toutes les [`DELAI_NOUVEL_ESSAI`] tant qu'elle n'est pas ouverte. Tant qu'elle ne l'est pas,
//!   les canaux ne sont pas fournis et les liens vers ces canaux gardent leur valeur de base.
//! - `Fichier` : un fichier audio (`fichier`, chemin relatif au projet) analysé par
//!   [`projekt_audio::FilePlayer`]. Il est décodé dans un fil de fond (le rendu n'attend
//!   pas), joué sur la sortie audio par défaut si `muet` est faux, et analysé sur une horloge
//!   interne sinon (analyse seule, la musique jouée ailleurs). `lecture` et `boucle` règlent le
//!   transport. Les commandes `play`, `pause` et `seek` (voir `Engine::commande`) agissent
//!   sur le fichier. Un fichier absent ou illisible met le nœud en erreur.
//!
//! `gain` et `lissage` s'appliquent aux bandes et au niveau dans les deux sources ; les attaques
//! sont rendues telles quelles (elles décroissent déjà d'elles-mêmes).

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use projekt_audio::{AudioInput, FilePlayer, CHANNEL_NAMES, Track};

use crate::fichiers::resoudre_chemin;
use crate::{Contexte, Operateur, Params, Resultat, operateur};

/// Canaux continus (bandes et niveau), lissés ; les trois suivants sont les attaques.
const CONTINUS: usize = 4;

/// Nombre de canaux publiés par une analyse (bandes, niveau, attaques).
const NB_CANAUX: usize = CHANNEL_NAMES.len();

/// Rang du canal `niveau` dans [`CHANNEL_NAMES`].
const INDICE_NIVEAU: usize = 3;

/// Valeur du paramètre `source` pour un fichier (0 = périphérique, valeur par défaut).
const SOURCE_FICHIER: i32 = 1;

/// Délai entre deux tentatives d'ouverture d'une entrée qui n'est pas ouverte.
pub const DELAI_NOUVEL_ESSAI: Duration = Duration::from_secs(2);

/// Vrai si une nouvelle tentative d'ouverture est due (jamais tentée, ou dernière tentative
/// remontant à au moins [`DELAI_NOUVEL_ESSAI`]).
pub fn nouvel_essai_du(derniere: Option<Instant>, maintenant: Instant) -> bool {
    derniere.is_none_or(|t| maintenant.saturating_duration_since(t) >= DELAI_NOUVEL_ESSAI)
}

/// Fichier analysé (source Fichier) : décodé dans un fil de fond, puis lu par un
/// [`FilePlayer`].
#[derive(Default)]
struct FichierAnalyse {
    /// Valeur du paramètre `fichier` chargée ou en cours de chargement.
    nom: String,
    /// Résultat du décodage, attendu sans bloquer le rendu.
    chargement: Option<Receiver<Result<Track, String>>>,
    lecteur: Option<FilePlayer>,
    /// Raison de l'échec de décodage (fichier absent ou illisible), gardée jusqu'au prochain
    /// changement de `fichier`.
    echec: Option<String>,
    /// Dernière tentative d'ouverture de la sortie audio.
    derniere_sortie: Option<Instant>,
    /// Valeur précédente de `lecture`, pour n'agir qu'à son changement.
    lecture_prec: Option<bool>,
}

impl FichierAnalyse {
    /// Repart de `nom` : décodage en fil de fond (rien si le nom est vide).
    fn charger(&mut self, nom: &str, dossier_projet: Option<&Path>) {
        *self = Self { nom: nom.to_string(), ..Self::default() };
        let chemin = resoudre_chemin(nom, dossier_projet);
        let (tx, rx) = mpsc::channel();
        let lance = std::thread::Builder::new().name("projekt-audio-analyse-decodage".into()).spawn(move || {
            let _ = tx.send(projekt_audio::decode_file(&chemin));
        });
        match lance {
            Ok(_) => self.chargement = Some(rx),
            Err(e) => self.echec = Some(format!("thread de décodage impossible : {e}")),
        }
    }

    /// Récupère le résultat du décodage s'il est prêt.
    fn sonder(&mut self) {
        let Some(rx) = self.chargement.as_ref() else { return };
        let recu = rx.try_recv();
        match recu {
            Ok(Ok(piste)) => {
                self.lecteur = Some(FilePlayer::from_track(piste));
                self.chargement = None;
            }
            Ok(Err(e)) => {
                self.echec = Some(format!("fichier audio « {} » : {e}", self.nom));
                self.chargement = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.echec = Some(format!("fichier audio « {} » : décodage interrompu", self.nom));
                self.chargement = None;
            }
        }
    }
}

#[derive(Default)]
struct AnalyseAudio {
    /// Périphérique demandé et son entrée partagée (`None` : en attente d'un nouvel essai).
    entree: Option<(String, Arc<AudioInput>)>,
    /// Dernière tentative d'ouverture de l'entrée.
    derniere_tentative: Option<Instant>,
    /// Raison du dernier échec d'ouverture, affichée sur le nœud jusqu'à la prochaine réussite.
    echec: Option<String>,
    /// Valeurs lissées des canaux continus.
    lisse: [f32; CONTINUS],
    /// Fichier de la source Fichier (vide en source Périphérique).
    fichier: FichierAnalyse,
    /// Niveau capté avant gain, relevé à la dernière évaluation (`None` si rien n'est ouvert).
    niveau_brut: Option<f32>,
}

impl AnalyseAudio {
    /// Valeurs de l'entrée d'un périphérique (source Périphérique).
    fn valeurs_peripherique(&mut self, peripherique: &str, maintenant: Instant) -> Result<[f32; NB_CANAUX], String> {
        // Changement de périphérique : nouvelle entrée, essai immédiat.
        if self.entree.as_ref().is_some_and(|(p, _)| p != peripherique) {
            self.entree = None;
            self.derniere_tentative = None;
        }
        // Entrée en échec : on la lâche (un nouvel essai ouvre une entrée neuve, voir `partage`)
        // et on garde la raison pour le panneau.
        if let Some((_, e)) = self.entree.as_ref()
            && !e.is_open()
            && let Some(motif) = e.error()
        {
            self.echec = Some(motif);
            self.entree = None;
        }
        if self.entree.is_none() && nouvel_essai_du(self.derniere_tentative, maintenant) {
            let entree = projekt_audio::shared(peripherique);
            self.entree = Some((peripherique.to_string(), entree));
            self.derniere_tentative = Some(maintenant);
        }
        let nom = if peripherique.is_empty() { "par défaut" } else { peripherique };
        let Some((_, entree)) = self.entree.as_ref() else {
            let prochain = self.derniere_tentative.map_or(0.0, |t| {
                DELAI_NOUVEL_ESSAI.saturating_sub(maintenant.saturating_duration_since(t)).as_secs_f32()
            });
            let motif = self.echec.as_deref().unwrap_or("ouverture impossible");
            return Err(format!("entrée audio « {nom} » : {motif} ; nouvel essai dans {prochain:.0} s"));
        };
        if !entree.is_open() {
            return Err(format!("entrée audio « {nom} » : ouverture en cours"));
        }
        self.echec = None;
        Ok(entree.snapshot().values())
    }

    /// Valeurs du fichier (source Fichier) : décodage en fond, sortie audio si `muet` est faux,
    /// transport et analyse du lecteur.
    fn valeurs_fichier(&mut self, ctx: &Contexte<'_>, maintenant: Instant) -> Result<[f32; NB_CANAUX], String> {
        let nom = ctx.params.texte("file");
        if nom.trim().is_empty() {
            return Err("aucun fichier audio choisi (paramètre « fichier »)".into());
        }
        if nom != self.fichier.nom {
            self.fichier.charger(&nom, ctx.dossier_projet);
        }
        self.fichier.sonder();
        if let Some(e) = self.fichier.echec.as_ref() {
            return Err(e.clone());
        }
        let Some(lecteur) = self.fichier.lecteur.as_mut() else {
            return Err(format!("fichier audio « {nom} » : chargement en cours"));
        };

        lecteur.set_loop(ctx.params.booleen("loop"));
        if ctx.params.booleen("muted") {
            // Analyse seule : l'horloge interne fait avancer le fichier, sans son.
            lecteur.close_output();
        } else if !lecteur.is_output_open() && nouvel_essai_du(self.fichier.derniere_sortie, maintenant) {
            // Sortie par défaut ; sans carte son, l'horloge interne prend le relais.
            let _ = lecteur.open_output("");
            self.fichier.derniere_sortie = Some(maintenant);
        }
        let lecture = ctx.params.booleen("playing");
        if self.fichier.lecture_prec != Some(lecture) {
            if lecture {
                lecteur.play();
            } else {
                lecteur.pause();
            }
            self.fichier.lecture_prec = Some(lecture);
        }
        lecteur.update(maintenant);
        Ok(lecteur.analyze().values())
    }
}

impl Operateur for AnalyseAudio {
    fn temporel(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let gain = ctx.params.float("gain").max(0.0);
        let lissage = ctx.params.float("smoothing").clamp(0.0, 0.99);
        let maintenant = Instant::now();
        // Remis à zéro : ne reste à `Some` que si l'entrée capte réellement cette évaluation.
        self.niveau_brut = None;

        let valeurs = if ctx.params.entier("source") == SOURCE_FICHIER {
            // Le micro n'est plus tenu en source Fichier.
            self.entree = None;
            self.derniere_tentative = None;
            self.valeurs_fichier(ctx, maintenant)?
        } else {
            // Retour à la source Périphérique : le fichier est déchargé.
            if !self.fichier.nom.is_empty() {
                self.fichier = FichierAnalyse::default();
            }
            let peripherique = ctx.params.texte("device");
            let valeurs = self.valeurs_peripherique(&peripherique, maintenant)?;
            self.niveau_brut = Some(valeurs[INDICE_NIVEAU]);
            valeurs
        };

        let mut canaux = Vec::with_capacity(NB_CANAUX);
        for (i, (nom, v)) in CHANNEL_NAMES.iter().zip(valeurs).enumerate() {
            let rendu = if i < CONTINUS {
                let cible = (v * gain).clamp(0.0, 1.0);
                self.lisse[i] = lissage * self.lisse[i] + (1.0 - lissage) * cible;
                self.lisse[i]
            } else {
                v
            };
            canaux.push((nom.to_string(), rendu));
        }
        Ok(Resultat::Canaux(canaux))
    }

    fn niveau_capte(&self) -> Option<f32> {
        self.niveau_brut
    }

    fn info(&self) -> Option<String> {
        if self.fichier.chargement.is_some() {
            return Some("chargement du fichier...".into());
        }
        let l = self.fichier.lecteur.as_ref()?;
        let sortie = match (l.is_output_open(), l.output_error()) {
            (true, _) => "sortie audio".to_string(),
            (false, Some(e)) => format!("sans son, horloge interne ({e})"),
            (false, None) => "sans son, horloge interne".to_string(),
        };
        Some(format!("{:.1} s, {} Hz, {sortie}", l.duration(), l.sample_rate()))
    }

    fn commande(&mut self, nom: &str, valeur: f32) -> Result<(), String> {
        let l = self
            .fichier
            .lecteur
            .as_mut()
            .ok_or("aucun fichier audio chargé dans ce nœud (source Fichier requise)")?;
        match nom {
            "play" => l.play(),
            "pause" => l.pause(),
            "seek" => l.seek(f64::from(valeur)),
            autre => return Err(format!("commande inconnue : {autre} (play, pause, seek)")),
        }
        Ok(())
    }
}

operateur!("audio.analysis", AnalyseAudio);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};
    use std::process::Command;

    #[test]
    fn nouvel_essai_suit_le_delai() {
        let t0 = Instant::now();
        assert!(nouvel_essai_du(None, t0), "jamais tentée : essai immédiat");
        assert!(!nouvel_essai_du(Some(t0), t0 + Duration::from_millis(1999)));
        assert!(nouvel_essai_du(Some(t0), t0 + DELAI_NOUVEL_ESSAI));
    }

    #[test]
    fn sans_peripherique_l_erreur_est_signalee_et_reessayee() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "audio.analysis");
        param(
            &mut g,
            n,
            "device",
            ParamValue::Text("projekt-test-peripherique-absent".into()),
        );
        // Projet ancien : sans `source`, le nœud reste sur le périphérique.
        // Le thread d'ouverture échoue vite : l'erreur arrive sur le nœud, sans canaux.
        let mut signale = false;
        for i in 0..500 {
            // Un temps différent à chaque image, comme dans l'application (nœud temporel).
            e.evaluate(g.graph(), i as f32 * 0.016, &[n]).unwrap();
            if e.erreur(n).is_some_and(|m| m.contains("nouvel essai")) {
                signale = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(signale, "erreur sur le nœud : {:?}", e.erreur(n));
        assert!(e.erreur(n).unwrap().contains("projekt-test-peripherique-absent"));
        assert!(!e.erreur(n).unwrap().contains("file"), "pas la source Fichier");
        assert!(e.canaux(n).is_empty(), "pas de canaux sans entrée");
    }

    fn canal(e: &crate::Engine, n: NodeId, nom: &str) -> f32 {
        e.canaux(n).iter().find(|(k, _)| k == nom).unwrap_or_else(|| panic!("canal {nom}")).1
    }

    /// Fichier généré par ffmpeg (sans ffmpeg, le test est sauté).
    fn fichier_test(nom: &str) -> Option<std::path::PathBuf> {
        let d = std::env::temp_dir().join(format!("projekt-analyse-fichier-{}", std::process::id()));
        std::fs::create_dir_all(&d).ok()?;
        let p = d.join(nom);
        let ok = Command::new("ffmpeg")
            .args(["-y", "-v", "error", "-f", "lavfi", "-i"])
            .arg("aevalsrc='0.8*sin(2*PI*1000*t)*lt(mod(t,0.5),0.005)':s=44100:d=3")
            .args(["-ar", "44100", "-ac", "2"])
            .arg(&p)
            .status()
            .ok()?
            .success();
        ok.then_some(p)
    }

    /// Source Fichier : un souffle toutes les 0,5 s, analysé en muet (sans son, horloge interne).
    /// Les attaques doivent tomber sur une grille de 0,5 s (phase relative à la première).
    #[test]
    fn source_fichier_donne_des_attaques_aux_bons_instants() {
        let Some(mut e) = moteur() else { return };
        let Some(chemin) = fichier_test("clics.wav") else {
            eprintln!("test sauté : ffmpeg indisponible");
            return;
        };
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "audio.analysis");
        param(&mut g, n, "source", ParamValue::Int(SOURCE_FICHIER));
        param(&mut g, n, "file", ParamValue::Text(chemin.display().to_string()));
        param(&mut g, n, "muted", ParamValue::Bool(true));
        param(&mut g, n, "loop", ParamValue::Bool(false));

        // Le décodage est en fond : on évalue jusqu'à voir des canaux, puis on suit 2,6 s réelles.
        // Le temps d'une attaque n'est connu qu'à l'évaluation qui la voit : son incertitude est
        // l'intervalle entre deux évaluations (plus long quand les tests tournent en parallèle).
        let debut = Instant::now();
        let mut attaques: Vec<f64> = Vec::new();
        let mut haut = false;
        let mut vu_niveau = 0.0f32;
        let mut intervalle_max = 0.0f64;
        let mut precedent = 0.0f64;
        let (mut premiere_mesure, mut nb_mesures) = (None::<f64>, 0u32);
        let mut t = 0.0f32;
        while debut.elapsed() < Duration::from_millis(2600) {
            t += 0.01;
            e.evaluate(g.graph(), t, &[n]).unwrap();
            assert!(e.erreur(n).is_none() || e.canaux(n).is_empty(), "{:?}", e.erreur(n));
            let maintenant = debut.elapsed().as_secs_f64();
            intervalle_max = intervalle_max.max(maintenant - precedent);
            precedent = maintenant;
            if e.canaux(n).is_empty() {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            premiere_mesure.get_or_insert(maintenant);
            nb_mesures += 1;
            vu_niveau = vu_niveau.max(canal(&e, n, "level"));
            let max = canal(&e, n, "bass_attack").max(canal(&e, n, "mids_attack")).max(canal(&e, n, "treble_attack"));
            if max > 0.5 && !haut {
                attaques.push(maintenant);
            }
            haut = max > 0.3;
            std::thread::sleep(Duration::from_millis(5));
        }
        std::fs::remove_file(chemin).ok();

        assert!(attaques.len() >= 3, "attaques trop peu nombreuses : {attaques:?}");
        let premiere = attaques[0];
        // Tolérance : la mesure (deux évaluations pour la référence, une pour chaque attaque) et
        // le délai de détection de l'analyseur.
        let tolerance = 0.07 + 2.0 * intervalle_max;
        for a in &attaques {
            let d = (a - premiere) / 0.5;
            assert!(
                (d - d.round()).abs() * 0.5 < tolerance,
                "attaque hors de la grille de 0,5 s (tolérance {tolerance:.3} s) : {attaques:?}"
            );
        }
        // `level` is the RMS of the last analysis step only (STEP samples, about 6 ms): a 5 ms click
        // shows in it only if an evaluation falls right after it. With evaluations spaced much more
        // than that (machine under load), every click can be missed while the attacks, which decay
        // slowly, are still seen. The level is then required only when the sampling was fine enough.
        let pas_mesure = projekt_audio::STEP as f64 / 44_100.0;
        let intervalle_moyen = premiere_mesure.map_or(f64::INFINITY, |p| (precedent - p) / f64::from(nb_mesures.max(2) - 1));
        assert!(
            vu_niveau > 0.1 || intervalle_moyen > 2.0 * (pas_mesure + 0.005),
            "niveau jamais monté : le fichier n'a pas été analysé ({vu_niveau}, intervalle moyen {intervalle_moyen:.4} s)"
        );
    }

    /// Fichier absent : erreur lisible sur le nœud, sans canaux et sans blocage du rendu.
    #[test]
    fn fichier_absent_donne_une_erreur_sans_bloquer() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "audio.analysis");
        param(&mut g, n, "source", ParamValue::Int(SOURCE_FICHIER));
        param(&mut g, n, "file", ParamValue::Text("/projekt/absent-analyse.mp3".into()));
        let mut signale = false;
        for i in 0..500 {
            let debut = Instant::now();
            e.evaluate(g.graph(), i as f32 * 0.016, &[n]).unwrap();
            assert!(debut.elapsed() < Duration::from_millis(500), "le rendu ne doit pas attendre le décodage");
            if e.erreur(n).is_some() {
                signale = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(signale, "erreur attendue sur le nœud");
        assert!(e.erreur(n).unwrap().contains("absent-analyse.mp3"), "{:?}", e.erreur(n));
        assert!(e.canaux(n).is_empty(), "pas de canaux sans fichier");
    }

    /// Sans fichier choisi, la source Fichier signale ce qui manque (pas de décodage).
    #[test]
    fn source_fichier_sans_nom_donne_une_erreur() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "audio.analysis");
        param(&mut g, n, "source", ParamValue::Int(SOURCE_FICHIER));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.erreur(n).is_some_and(|m| m.contains("aucun fichier")), "{:?}", e.erreur(n));
        assert!(e.commande(n, "pause", 0.0).is_err());
    }
}
