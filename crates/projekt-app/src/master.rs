//! Commandes du Master Projekt Link et état Ableton de l'interface, sans fenêtre.
//!
//! [`Pilotage::traiter`] transforme une commande reçue en réglage (fondu au noir) ou en
//! [`Effet`] que l'application exécute (plein écran, chargement d'une scène). Ainsi la logique
//! se teste sur un état factice, sans GPU ni fenêtre.

use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use projekt_graph::{Ableton, Graph};
use projekt_link::{Control, LinkSnapshot, SLOTS, StatusInfo};

/// Message renvoyé au Master pour `capture`, `export` et `export_cancel` (étape 6 du plan).
pub const MESSAGE_CAPTURE: &str = "capture et export : étape 6, pas encore disponibles";

/// Effet demandé à l'application par une commande.
#[derive(Clone, Debug, PartialEq)]
pub enum Effet {
    /// Ouvre (`true`) les sorties en plein écran, ou les ferme (`false`).
    PleinEcran(bool),
    /// Charge la scène `numero` (1 à 16) depuis le fichier `chemin`, en tâche de fond.
    Scene { numero: u8, chemin: PathBuf },
}

/// Réglages de séance et dernier état lisible du Master.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pilotage {
    /// Fondu au noir des fenêtres de sortie : 0 image normale, 1 noir total. Réglage de séance,
    /// non enregistré dans le projet.
    pub noir: f32,
    /// Numéro de la scène chargée (1 à 16), `None` si aucune.
    pub scene: Option<u8>,
    /// Nom de la scène chargée (nom de son fichier sans extension), vide si aucune.
    pub nom_scene: String,
    /// Dernier message, renvoyé dans le status du Master et affiché dans la barre d'état.
    pub message: String,
}

impl Pilotage {
    /// Traite une commande du Master.
    ///
    /// `table` : réglages Ableton du projet (table des scènes). `dossier` : dossier du projet,
    /// `None` s'il n'est pas enregistré. `modifie` : le projet a des changements non enregistrés
    /// (un changement de scène les remplacerait, il est donc refusé).
    pub fn traiter(&mut self, c: Control, table: &Ableton, dossier: Option<&Path>, modifie: bool) -> Option<Effet> {
        match c {
            Control::Black(v) => {
                if v.is_finite() {
                    self.noir = v.clamp(0.0, 1.0);
                }
                None
            }
            Control::Fullscreen(on) => Some(Effet::PleinEcran(on)),
            Control::Scene(n) => self.scene_demandee(n, table, dossier, modifie),
            Control::Capture(_) | Control::Export { .. } | Control::ExportCancel => {
                self.message = MESSAGE_CAPTURE.into();
                None
            }
        }
    }

    fn scene_demandee(&mut self, n: i32, table: &Ableton, dossier: Option<&Path>, modifie: bool) -> Option<Effet> {
        // 0 : ne rien changer.
        if n == 0 {
            return None;
        }
        let numero = match u8::try_from(n) {
            Ok(k) if (1..=Ableton::SCENES_MAX as u8).contains(&k) => k,
            _ => {
                self.message = format!("scène {n} hors de 1 à {}", Ableton::SCENES_MAX);
                return None;
            }
        };
        let Some(relatif) = table.scene(numero) else {
            self.message = format!("scène {numero} : aucun fichier dans la table des scènes");
            return None;
        };
        if !chemin_relatif_valide(relatif) {
            self.message = format!(
                "scène {numero} refusée : « {relatif} » doit être relatif au dossier du projet (sans « .. », ni chemin absolu)"
            );
            return None;
        }
        let Some(dossier) = dossier else {
            self.message = format!("scène {numero} : enregistrer le projet avant de charger une scène");
            return None;
        };
        if modifie {
            self.message = format!("scène {numero} refusée : projet modifié, enregistrer d'abord");
            return None;
        }
        self.message = format!("chargement de la scène {numero}...");
        Some(Effet::Scene { numero, chemin: dossier.join(relatif) })
    }

    /// Enregistre la scène chargée (après lecture réussie).
    pub fn charge(&mut self, numero: u8, nom: &str) {
        self.scene = Some(numero);
        self.nom_scene = nom.to_string();
        self.message = format!("scène {numero} : {nom}");
    }

    /// Message d'erreur ou d'état à afficher et à renvoyer au Master.
    pub fn signaler(&mut self, texte: impl Into<String>) {
        self.message = texte.into();
    }

    /// État renvoyé à Projekt Link Master dans `/projekt/status`. La capture reste désarmée et
    /// l'export sans avancement tant que l'étape 6 n'est pas faite.
    pub fn statut(&self) -> StatusInfo {
        StatusInfo { scene: self.nom_scene.clone(), capture: 0, export_progress: -1.0, message: self.message.clone() }
    }
}

/// Vrai si `relatif` reste dans le dossier du projet : ni chemin absolu, ni racine, ni lettre de
/// lecteur, ni composante « .. ». Seuls les noms et « . » sont admis.
pub fn chemin_relatif_valide(relatif: &str) -> bool {
    let chemin = Path::new(relatif);
    !chemin.is_absolute()
        && !chemin.has_root()
        && chemin.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// Lit et décode une scène en tâche de fond : le rendu n'attend pas le disque.
pub fn lire_scene(chemin: PathBuf) -> Receiver<Result<Graph, String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let resultat = std::fs::read_to_string(&chemin)
            .map_err(|e| format!("lecture de {} : {e}", chemin.display()))
            .and_then(|texte| Graph::from_json(&texte).map_err(|e| format!("{} : {e}", chemin.display())));
        let _ = tx.send(resultat);
    });
    rx
}

/// Message de la barre d'état quand la réception Projekt Link ne démarre pas (port occupé...).
pub fn message_erreur_liaison(port: u16, erreur: &io::Error) -> String {
    if erreur.kind() == io::ErrorKind::AddrInUse {
        return format!(
            "une autre instance de Projekt utilise déjà le port Projekt Link {port} (port occupé) ; réception Ableton désactivée. Fermez l'autre instance ou changez PROJEKT_LINK_PORT."
        );
    }
    format!("Projekt Link : impossible d'écouter sur le port {port} ({erreur}) ; réception Ableton désactivée. Libérez le port ou changez PROJEKT_LINK_PORT.")
}

/// Slot présent, vu par l'indicateur d'état.
#[derive(Clone, Debug, PartialEq)]
pub struct SlotActif {
    pub slot: u8,
    /// Nom donné dans le projet, ou « slot n ».
    pub nom: String,
    /// Kind annoncé par le plugin (`notes`, `fx`).
    pub kind: String,
    /// Notes tenues en ce moment sur ce slot.
    pub notes_tenues: usize,
}

/// Ce que l'indicateur d'état Ableton montre, tiré d'un instantané.
#[derive(Clone, Debug, PartialEq)]
pub struct Resume {
    /// Un slot répond ou le transport a été reçu.
    pub connecte: bool,
    /// Tempo, s'il a été reçu.
    pub bpm: Option<f32>,
    /// Position du transport en noires, extrapolée.
    pub position: Option<f64>,
    pub lecture: bool,
    pub slots: Vec<SlotActif>,
}

/// Résume un instantané Ableton pour l'interface, avec les noms de slots du projet.
pub fn resume(snap: &LinkSnapshot, table: &Ableton) -> Resume {
    let slots: Vec<SlotActif> = (1..=SLOTS as u8)
        .filter(|&s| snap.present(s))
        .map(|s| {
            let kind = snap.slot(s).map(|x| x.kind.clone()).unwrap_or_default();
            SlotActif {
                slot: s,
                nom: table.slot_name(s).map_or_else(|| format!("slot {s}"), str::to_string),
                kind,
                notes_tenues: snap.slot(s).map_or(0, |x| x.held().len()),
            }
        })
        .collect();
    let t = snap.transport();
    let recu = t.received_at.is_some();
    Resume {
        connecte: recu || !slots.is_empty(),
        bpm: recu.then_some(t.bpm),
        position: recu.then(|| snap.position()),
        lecture: t.playing,
        slots,
    }
}

/// Texte de la barre d'état pour un résumé.
pub fn texte_resume(r: &Resume) -> String {
    if !r.connecte {
        return "Ableton : en attente de Projekt Link".into();
    }
    let mut s = String::from("Ableton");
    if let Some(bpm) = r.bpm {
        let etat = if r.lecture { "lecture" } else { "arrêt" };
        s += &format!(" : {bpm:.1} bpm, {etat}");
        if let Some(pos) = r.position {
            s += &format!(", position {pos:.2}");
        }
    }
    for a in &r.slots {
        s += &format!(" | {} {} ({}, {} tenues)", a.slot, a.nom, a.kind, a.notes_tenues);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_link::LinkHandle;
    use projekt_link_core::osc::{encode_event, encode_hello};
    use projekt_link_core::Event;
    use std::collections::BTreeMap;
    use std::net::UdpSocket;
    use std::time::Duration;

    fn table() -> Ableton {
        Ableton {
            scenes: vec!["scenes/intro.projekt".into(), String::new(), "scenes/drop.projekt".into()],
            slot_names: BTreeMap::from([(1, "Kick".to_string())]),
        }
    }

    fn dossier() -> PathBuf {
        PathBuf::from("/projet")
    }

    #[test]
    fn le_fondu_au_noir_est_borne_et_ne_touche_pas_le_projet() {
        let mut p = Pilotage::default();
        assert_eq!(p.traiter(Control::Black(0.5), &table(), None, false), None);
        assert_eq!(p.noir, 0.5);
        p.traiter(Control::Black(3.0), &table(), None, false);
        assert_eq!(p.noir, 1.0);
        p.traiter(Control::Black(-1.0), &table(), None, false);
        assert_eq!(p.noir, 0.0);
        p.traiter(Control::Black(f32::NAN), &table(), None, false);
        assert_eq!(p.noir, 0.0, "valeur non finie ignorée");
    }

    #[test]
    fn le_plein_ecran_est_un_effet_pour_l_application() {
        let mut p = Pilotage::default();
        assert_eq!(p.traiter(Control::Fullscreen(true), &table(), None, false), Some(Effet::PleinEcran(true)));
        assert_eq!(p.traiter(Control::Fullscreen(false), &table(), None, false), Some(Effet::PleinEcran(false)));
    }

    #[test]
    fn la_scene_vient_de_la_table_relative_au_projet() {
        let mut p = Pilotage::default();
        let e = p.traiter(Control::Scene(3), &table(), Some(&dossier()), false);
        assert_eq!(e, Some(Effet::Scene { numero: 3, chemin: dossier().join("scenes/drop.projekt") }));
    }

    #[test]
    fn les_scenes_impossibles_sont_signalees_sans_effet() {
        let mut p = Pilotage::default();
        assert_eq!(p.traiter(Control::Scene(0), &table(), Some(&dossier()), false), None);
        assert!(p.message.is_empty(), "0 ne change rien");
        assert_eq!(p.traiter(Control::Scene(2), &table(), Some(&dossier()), false), None);
        assert!(p.message.contains("aucun fichier"));
        assert_eq!(p.traiter(Control::Scene(17), &table(), Some(&dossier()), false), None);
        assert!(p.message.contains("hors de 1 à 16"));
        assert_eq!(p.traiter(Control::Scene(3), &table(), None, false), None);
        assert!(p.message.contains("enregistrer le projet"));
        assert_eq!(p.traiter(Control::Scene(3), &table(), Some(&dossier()), true), None);
        assert!(p.message.contains("refusée"));
    }

    #[test]
    fn une_scene_hors_du_dossier_du_projet_est_refusee() {
        let mut p = Pilotage::default();
        for mauvais in ["/etc/scene.projekt", "../autre/scene.projekt", "scenes/../../scene.projekt"] {
            let table = Ableton { scenes: vec![mauvais.into()], slot_names: Default::default() };
            assert_eq!(p.traiter(Control::Scene(1), &table, Some(&dossier()), false), None, "{mauvais}");
            assert!(p.message.contains("refusée") && p.message.contains("relatif"), "{}", p.message);
        }
        let ok = Ableton { scenes: vec!["./scenes/intro.projekt".into()], slot_names: Default::default() };
        assert!(p.traiter(Control::Scene(1), &ok, Some(&dossier()), false).is_some());
    }

    #[test]
    fn capture_et_export_repondent_etape_6() {
        let mut p = Pilotage::default();
        for c in [Control::Capture(true), Control::Export { width: 1920, height: 1080, fps: 30 }, Control::ExportCancel] {
            assert_eq!(p.traiter(c, &table(), None, false), None);
            assert_eq!(p.message, MESSAGE_CAPTURE);
        }
    }

    #[test]
    fn le_statut_renvoie_scene_capture_export_et_message() {
        let mut p = Pilotage::default();
        assert_eq!(p.statut(), StatusInfo { scene: String::new(), capture: 0, export_progress: -1.0, message: String::new() });
        p.charge(2, "intro");
        p.traiter(Control::ExportCancel, &table(), None, false);
        assert_eq!(
            p.statut(),
            StatusInfo { scene: "intro".into(), capture: 0, export_progress: -1.0, message: MESSAGE_CAPTURE.into() }
        );
        assert_eq!(p.scene, Some(2));
    }

    #[test]
    fn une_scene_se_lit_sans_bloquer_et_une_erreur_arrive_dans_le_canal() {
        let d = std::env::temp_dir().join(format!("projekt-master-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let ok = d.join("intro.projekt");
        std::fs::write(&ok, Graph::new().to_json()).unwrap();
        let g = lire_scene(ok).recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        assert_eq!(g, Graph::new());
        let bad = d.join("absent.projekt");
        let e = lire_scene(bad).recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(e.unwrap_err().contains("lecture de"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn un_port_occupe_donne_un_message_clair() {
        let occupe = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = occupe.local_addr().unwrap();
        let erreur = LinkHandle::start_on(addr).err().expect("port occupé");
        let m = message_erreur_liaison(addr.port(), &erreur);
        assert!(m.contains(&addr.port().to_string()));
        assert!(m.contains("réception Ableton désactivée"));
    }

    #[test]
    fn l_indicateur_montre_le_tempo_les_slots_et_les_notes() {
        let h = LinkHandle::start_on("127.0.0.1:0".parse().unwrap()).unwrap();
        let dest = h.local_addr().unwrap();
        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut b = Vec::new();
        encode_hello(&mut b, 1, "notes", "0.1");
        tx.send_to(&b, dest).unwrap();
        encode_event(&mut b, &Event::Transport { playing: true, bpm: 120.0, beats: 4.0, num: 4, den: 4 });
        tx.send_to(&b, dest).unwrap();
        encode_event(&mut b, &Event::Note { slot: 1, note: 36, velocity: 0.8, channel: 1 });
        tx.send_to(&b, dest).unwrap();
        let attendu = |h: &LinkHandle| {
            let r = resume(&h.snapshot(), &table());
            r.bpm == Some(120.0) && r.slots.first().is_some_and(|s| s.notes_tenues == 1)
        };
        let mut r = None;
        for _ in 0..200 {
            if attendu(&h) {
                r = Some(resume(&h.snapshot(), &table()));
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let r = r.expect("l'état Ableton arrive par UDP");
        assert!(r.connecte && r.lecture);
        assert_eq!(r.slots[0].nom, "Kick");
        assert_eq!(r.slots[0].kind, "notes");
        let texte = texte_resume(&r);
        assert!(texte.contains("120.0 bpm, lecture"), "{texte}");
        assert!(texte.contains("1 Kick (notes, 1 tenues)"), "{texte}");

        // Une note relâchée : le nœud n'est plus tenu, l'indicateur le suit.
        encode_event(&mut b, &Event::Note { slot: 1, note: 36, velocity: 0.0, channel: 1 });
        tx.send_to(&b, dest).unwrap();
        let mut vide = false;
        for _ in 0..200 {
            if resume(&h.snapshot(), &table()).slots[0].notes_tenues == 0 {
                vide = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(vide);
    }

    #[test]
    fn sans_slot_ni_transport_l_indicateur_attend() {
        let h = LinkHandle::start_on("127.0.0.1:0".parse().unwrap()).unwrap();
        let r = resume(&h.snapshot(), &table());
        assert!(!r.connecte);
        assert_eq!(texte_resume(&r), "Ableton : en attente de Projekt Link");
    }
}
