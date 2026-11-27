//! `audio.lecteur` : lit un fichier audio (mp3, wav, flac, ogg), le joue sur une sortie audio
//! et publie transport et analyse du son du fichier (voir `projekt_audio::LecteurFichier`).
//!
//! Canaux : `playing` (0/1), `bpm`, `beats`, `beat`, `bar`, `pulse` (mêmes noms et mêmes
//! sens que `ableton.transport`, le nœud peut le remplacer dans un graphe), `position` et
//! `duree` (secondes), puis l'analyse : `basses`, `mediums`, `aigus`, `niveau`,
//! `attaque_basses`, `attaque_mediums`, `attaque_aigus`.
//!
//! - Le fichier est décodé dans un fil de fond ; sans fichier ou pendant le chargement, les
//!   canaux valent 0. Un fichier illisible met le nœud en erreur.
//! - Sans sortie audio (pas de carte son, Xvfb, périphérique introuvable ou perdu) une horloge
//!   interne fait avancer la lecture ; la sortie est réessayée toutes les
//!   [`DELAI_NOUVEL_ESSAI`].
//! - `lecture` et `depart` agissent quand leur valeur change (un lien qui les pilote marche
//!   donc) : on peut aussi lancer `lecture`, `pause` et `aller_a` par
//!   [`crate::Engine::commande`] (interface, MCP), sans toucher aux paramètres.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use projekt_audio::{LecteurFichier, NOMS_CANAUX, Piste};

use crate::fichiers::resoudre_chemin;
use crate::{Contexte, Operateur, Params, Resultat, operateur};

/// Délai entre deux tentatives d'ouverture de la sortie audio.
pub const DELAI_NOUVEL_ESSAI: Duration = Duration::from_secs(5);

const CANAUX_TRANSPORT: [&str; 8] = ["playing", "bpm", "beats", "beat", "bar", "pulse", "position", "duree"];

struct Chargement {
    fichier: String,
    recu: Receiver<Result<Piste, String>>,
}

#[derive(Default)]
struct LecteurAudio {
    lecteur: Option<LecteurFichier>,
    /// Fichier (valeur du paramètre) du lecteur chargé ou en cours de chargement.
    fichier: String,
    chargement: Option<Chargement>,
    echec: Option<String>,
    /// Sortie demandée par le dernier `device` et date de la dernière tentative.
    device: Option<String>,
    derniere_tentative: Option<Instant>,
    /// Valeurs précédentes de `lecture` et `depart`, pour n'agir qu'à leur changement.
    lecture_prec: Option<bool>,
    depart_prec: Option<f32>,
}

impl LecteurAudio {
    fn demarrer_chargement(&mut self, fichier: &str, ctx: &Contexte<'_>) {
        self.lecteur = None;
        self.echec = None;
        self.chargement = None;
        self.fichier = fichier.to_string();
        self.device = None;
        self.lecture_prec = None;
        self.depart_prec = None;
        if fichier.trim().is_empty() {
            return;
        }
        let chemin = resoudre_chemin(fichier, ctx.dossier_projet);
        let (tx, rx) = mpsc::channel();
        let lance = std::thread::Builder::new().name("projekt-audio-decodage".into()).spawn(move || {
            let _ = tx.send(projekt_audio::decoder(&chemin));
        });
        match lance {
            Ok(_) => self.chargement = Some(Chargement { fichier: fichier.to_string(), recu: rx }),
            Err(e) => self.echec = Some(format!("thread de décodage impossible : {e}")),
        }
    }

    fn sonder_chargement(&mut self) {
        let Some(c) = self.chargement.as_ref() else { return };
        match c.recu.try_recv() {
            Ok(Ok(piste)) => {
                self.lecteur = Some(LecteurFichier::depuis_piste(piste));
                self.chargement = None;
            }
            Ok(Err(e)) => {
                self.echec = Some(format!("{} : {e}", c.fichier));
                self.chargement = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.echec = Some(format!("{} : décodage interrompu", c.fichier));
                self.chargement = None;
            }
        }
    }
}

impl Operateur for LecteurAudio {
    fn temporel(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let fichier = ctx.params.texte("fichier");
        if fichier != self.fichier {
            self.demarrer_chargement(&fichier, ctx);
        }
        self.sonder_chargement();
        if let Some(e) = self.echec.as_ref() {
            return Err(e.clone());
        }
        let maintenant = Instant::now();
        let bpm = f64::from(ctx.params.float("tempo")).max(1.0);
        let vitesse = f64::from(ctx.params.float("vitesse").max(0.0));
        let Some(lecteur) = self.lecteur.as_mut() else {
            return Ok(Resultat::Canaux(
                CANAUX_TRANSPORT.iter().chain(NOMS_CANAUX.iter()).map(|n| (n.to_string(), 0.0)).collect(),
            ));
        };

        let device = ctx.params.texte("device");
        let a_changer = self.device.as_ref().is_none_or(|d| *d != device);
        let a_reessayer = !lecteur.sortie_ouverte()
            && self.derniere_tentative.is_none_or(|t| maintenant.saturating_duration_since(t) >= DELAI_NOUVEL_ESSAI);
        if a_changer || a_reessayer {
            // L'échec n'est pas une erreur du nœud : l'horloge interne prend le relais.
            let _ = lecteur.sortie(&device);
            self.device = Some(device);
            self.derniere_tentative = Some(maintenant);
        }

        lecteur.set_boucle(ctx.params.booleen("boucle"));
        lecteur.set_vitesse(vitesse as f32);
        lecteur.set_volume(ctx.params.float("volume"));
        lecteur.set_muet(ctx.params.booleen("muet"));
        let depart = ctx.params.float("depart");
        if self.depart_prec != Some(depart) {
            lecteur.aller_a(f64::from(depart));
            self.depart_prec = Some(depart);
        }
        let lecture = ctx.params.booleen("lecture");
        if self.lecture_prec != Some(lecture) {
            if lecture {
                lecteur.lire();
            } else {
                lecteur.pause();
            }
            self.lecture_prec = Some(lecture);
        }
        lecteur.mettre_a_jour(maintenant);

        let (beats, beat, bar, pulse) = projekt_audio::transport(
            lecteur.position(),
            bpm,
            f64::from(ctx.params.float("decalage")),
            f64::from(ctx.params.entier("signature").max(1)),
            f64::from(ctx.params.float("relache")),
            vitesse,
        );
        let transport = [
            if lecteur.lecture() { 1.0 } else { 0.0 },
            (bpm * vitesse) as f32,
            beats as f32,
            beat,
            bar,
            pulse,
            lecteur.position() as f32,
            lecteur.duree() as f32,
        ];
        let analyse = lecteur.analyse().valeurs();
        Ok(Resultat::Canaux(
            CANAUX_TRANSPORT
                .iter()
                .chain(NOMS_CANAUX.iter())
                .zip(transport.into_iter().chain(analyse))
                .map(|(nom, v)| (nom.to_string(), v))
                .collect(),
        ))
    }

    fn info(&self) -> Option<String> {
        if self.chargement.is_some() {
            return Some("chargement du fichier...".into());
        }
        let l = self.lecteur.as_ref()?;
        let sortie = match (l.sortie_ouverte(), l.erreur_sortie()) {
            (true, _) => "sortie audio".to_string(),
            (false, Some(e)) => format!("sans son, horloge interne ({e})"),
            (false, None) => "sans son, horloge interne".to_string(),
        };
        Some(format!("{:.1} s, {} Hz, {sortie}", l.duree(), l.frequence()))
    }

    fn commande(&mut self, nom: &str, valeur: f32) -> Result<(), String> {
        let l = self.lecteur.as_mut().ok_or("aucun fichier audio chargé dans ce nœud")?;
        match nom {
            "lecture" => l.lire(),
            "pause" => l.pause(),
            "aller_a" => l.aller_a(f64::from(valeur)),
            autre => return Err(format!("commande inconnue : {autre} (lecture, pause, aller_a)")),
        }
        Ok(())
    }
}

operateur!("audio.lecteur", LecteurAudio);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};
    use std::process::Command;

    fn canal(e: &crate::Engine, n: NodeId, nom: &str) -> f32 {
        e.canaux(n).iter().find(|(k, _)| k == nom).unwrap_or_else(|| panic!("canal {nom}")).1
    }

    fn fichier(nom: &str) -> Option<std::path::PathBuf> {
        let d = std::env::temp_dir().join(format!("projekt-lecteur-{}", std::process::id()));
        std::fs::create_dir_all(&d).ok()?;
        let p = d.join(nom);
        let ok = Command::new("ffmpeg")
            .args(["-y", "-v", "error", "-f", "lavfi", "-i"])
            .arg("aevalsrc='0.8*sin(2*PI*1000*t)*lt(mod(t,0.5),0.005)':s=44100:d=4")
            .args(["-ar", "44100", "-ac", "2"])
            .arg(&p)
            .status()
            .ok()?
            .success();
        ok.then_some(p)
    }

    /// Évalue le nœud jusqu'à ce que `ok` soit vrai (le décodage est dans un fil de fond).
    fn attendre(e: &mut crate::Engine, g: &History, n: NodeId, mut t: f32, ok: impl Fn(&crate::Engine) -> bool) -> f32 {
        for _ in 0..600 {
            t += 0.01;
            e.evaluate(g.graph(), t, &[n]).unwrap();
            if ok(e) {
                return t;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("condition jamais atteinte, erreur : {:?}", e.erreur(n));
    }

    #[test]
    fn lecture_wav_et_mp3_canaux_coherents_sans_sortie_audio() {
        let Some(mut e) = moteur() else { return };
        for nom in ["clics.wav", "clics.mp3"] {
            let Some(chemin) = fichier(nom) else {
                eprintln!("test sauté : ffmpeg indisponible");
                return;
            };
            let mut g = History::new(Graph::new());
            let n = ajouter(&mut g, "audio.lecteur");
            param(&mut g, n, "fichier", ParamValue::Texte(chemin.display().to_string()));
            // Sortie absente : le test ne joue jamais de son et passe par l'horloge interne.
            param(&mut g, n, "device", ParamValue::Texte("projekt-test-sortie-absente".into()));
            param(&mut g, n, "tempo", ParamValue::Float(120.0));
            param(&mut g, n, "boucle", ParamValue::Bool(false));
            let t = attendre(&mut e, &g, n, 0.0, |e| e.canaux(n).iter().any(|(k, v)| k == "duree" && *v > 3.0));
            assert!(e.erreur(n).is_none(), "{nom} : {:?}", e.erreur(n));
            assert!((canal(&e, n, "duree") - 4.0).abs() < 0.1, "{nom}");
            assert_eq!(canal(&e, n, "playing"), 1.0);
            assert_eq!(canal(&e, n, "bpm"), 120.0);

            // Attend que la position dépasse 1,2 s, puis vérifie la cohérence des canaux.
            attendre(&mut e, &g, n, t, |e| e.canaux(n).iter().any(|(k, v)| k == "position" && *v > 1.2));
            let pos = canal(&e, n, "position");
            assert!((canal(&e, n, "beats") - pos * 2.0).abs() < 1e-3, "{nom} beats/position");
            assert!((canal(&e, n, "beat") - (pos * 2.0).fract()).abs() < 1e-3);
            assert!((canal(&e, n, "bar") - (pos * 2.0 / 4.0).fract()).abs() < 1e-3);
            for k in ["basses", "mediums", "aigus", "niveau", "attaque_basses", "attaque_mediums", "attaque_aigus", "pulse"] {
                assert!((0.0..=1.0).contains(&canal(&e, n, k)), "{nom} {k}");
            }

            // Commandes : pause fige la position, aller_a la déplace, lecture reprend.
            e.commande(n, "pause", 0.0).unwrap();
            e.evaluate(g.graph(), 100.0, &[n]).unwrap();
            assert_eq!(canal(&e, n, "playing"), 0.0);
            e.commande(n, "aller_a", 2.5).unwrap();
            e.evaluate(g.graph(), 101.0, &[n]).unwrap();
            assert!((canal(&e, n, "position") - 2.5).abs() < 1e-3);
            assert!((canal(&e, n, "beats") - 5.0).abs() < 1e-3);
            assert!(e.commande(n, "danse", 0.0).is_err());
            std::fs::remove_file(chemin).ok();
        }
    }

    #[test]
    fn sans_fichier_canaux_nuls_et_fichier_illisible_en_erreur() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "audio.lecteur");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.erreur(n).is_none());
        assert_eq!(canal(&e, n, "playing"), 0.0);
        assert_eq!(canal(&e, n, "bpm"), 0.0);
        assert!(e.commande(n, "lecture", 0.0).is_err());
        param(&mut g, n, "fichier", ParamValue::Texte("/projekt/absent.mp3".into()));
        attendre(&mut e, &g, n, 0.0, |e| e.erreur(n).is_some());
        assert!(e.erreur(n).unwrap().contains("absent.mp3"));
    }
}
