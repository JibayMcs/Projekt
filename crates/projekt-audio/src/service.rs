//! Service de capture : un thread possède le flux cpal et l'analyse hors du rendu ; le rendu lit
//! l'instantané partagé (atomiques, sans verrou).
//!
//! Le callback cpal ne fait que convertir en mono et pousser le bloc dans un canal borné, sans
//! attendre : si l'analyse prend du retard, les blocs en trop sont jetés plutôt que de bloquer
//! le flux audio.

use crate::analyse::{Analyseur, Mesure};
#[cfg(target_os = "linux")]
use crate::pulse;
use cpal::Sample as _;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

/// Nombre de blocs mono en attente entre le callback et le thread d'analyse.
const BLOCS_EN_ATTENTE: usize = 64;

/// Nom de périphérique désignant le son joué par la machine : le monitor de la sortie par défaut
/// (PulseAudio / PipeWire sous Linux), ou le loopback WASAPI de la sortie par défaut (Windows).
pub const SORTIE_SYSTEME: &str = "sortie système";

/// Source désignée par un nom de périphérique (vide : entrée par défaut du système).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Source {
    EntreeDefaut,
    /// Entrée cpal, nommée comme dans [`peripheriques`].
    Entree(String),
    SortieSysteme,
    /// Source monitor PulseAudio, nommée comme dans [`peripheriques`].
    Moniteur(String),
}

/// Vrai pour un nom de source monitor PulseAudio (sortie système ou monitor d'un sink donné).
/// Testable sur toute plateforme ; la capture n'existe que sous Linux.
fn est_moniteur(nom: &str) -> bool {
    nom == "@DEFAULT_MONITOR@" || nom.ends_with(".monitor")
}

fn source_de(nom: &str) -> Source {
    if nom.is_empty() {
        Source::EntreeDefaut
    } else if nom == SORTIE_SYSTEME {
        Source::SortieSysteme
    } else if est_moniteur(nom) {
        Source::Moniteur(nom.to_string())
    } else {
        Source::Entree(nom.to_string())
    }
}

/// Liste proposée : la sortie système en tête, puis les monitors, puis les entrées cpal.
fn composer_liste(moniteurs: Vec<String>, entrees: Vec<String>) -> Vec<String> {
    let mut liste = vec![SORTIE_SYSTEME.to_string()];
    for nom in moniteurs.into_iter().chain(entrees) {
        if !liste.contains(&nom) {
            liste.push(nom);
        }
    }
    liste
}

/// Valeurs publiées, dans cet ordre : basses, médiums, aigus, niveau, puis les trois attaques.
const NB_VALEURS: usize = 7;

/// Dernier instantané publié par l'analyse. Chaque champ est lu sans verrou.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Instantane {
    /// Niveau normalisé des bandes (0 à 1).
    pub basses: f32,
    pub mediums: f32,
    pub aigus: f32,
    /// Niveau RMS (0 à 1).
    pub niveau: f32,
    /// Force des attaques par bande (0 à 1), décroissante.
    pub attaque_basses: f32,
    pub attaque_mediums: f32,
    pub attaque_aigus: f32,
}

impl Instantane {
    /// Les valeurs dans l'ordre de [`crate::NOMS_CANAUX`].
    pub fn valeurs(&self) -> [f32; NB_VALEURS] {
        [
            self.basses,
            self.mediums,
            self.aigus,
            self.niveau,
            self.attaque_basses,
            self.attaque_mediums,
            self.attaque_aigus,
        ]
    }

    pub(crate) fn depuis_mesure(m: &Mesure) -> Self {
        Self {
            basses: m.bandes[0],
            mediums: m.bandes[1],
            aigus: m.bandes[2],
            niveau: m.niveau,
            attaque_basses: m.attaques[0],
            attaque_mediums: m.attaques[1],
            attaque_aigus: m.attaques[2],
        }
    }
}

/// Espace partagé entre le thread d'analyse et les lecteurs.
struct Partage {
    valeurs: [AtomicU32; NB_VALEURS],
    ouvert: AtomicBool,
    erreur: Mutex<Option<String>>,
}

impl Partage {
    fn new() -> Self {
        Self {
            valeurs: std::array::from_fn(|_| AtomicU32::new(0)),
            ouvert: AtomicBool::new(false),
            erreur: Mutex::new(None),
        }
    }

    fn publier(&self, i: &Instantane) {
        for (slot, v) in self.valeurs.iter().zip(i.valeurs()) {
            slot.store(v.to_bits(), Ordering::Relaxed);
        }
    }

    fn lire(&self) -> Instantane {
        let v: [f32; NB_VALEURS] =
            std::array::from_fn(|k| f32::from_bits(self.valeurs[k].load(Ordering::Relaxed)));
        Instantane {
            basses: v[0],
            mediums: v[1],
            aigus: v[2],
            niveau: v[3],
            attaque_basses: v[4],
            attaque_mediums: v[5],
            attaque_aigus: v[6],
        }
    }

    fn signaler_erreur(&self, message: String) {
        self.ouvert.store(false, Ordering::Release);
        *self.erreur.lock().unwrap_or_else(|e| e.into_inner()) = Some(message);
    }
}

/// Une entrée audio capturée et analysée. Le thread s'arrête quand la dernière poignée est lâchée.
pub struct EntreeAudio {
    peripherique: String,
    partage: Arc<Partage>,
    arret: Arc<AtomicBool>,
}

impl EntreeAudio {
    fn demarrer(peripherique: String) -> Self {
        let partage = Arc::new(Partage::new());
        let arret = Arc::new(AtomicBool::new(false));
        let (p, a, nom) = (partage.clone(), arret.clone(), peripherique.clone());
        let lance = thread::Builder::new()
            .name("projekt-audio".into())
            .spawn(move || executer(&nom, p, a));
        if let Err(e) = lance {
            partage.signaler_erreur(format!("thread audio impossible : {e}"));
        }
        Self {
            peripherique,
            partage,
            arret,
        }
    }

    /// Nom du périphérique demandé (vide : entrée par défaut).
    pub fn peripherique(&self) -> &str {
        &self.peripherique
    }

    /// Dernier instantané. Zéros tant que rien n'a été analysé.
    pub fn instantane(&self) -> Instantane {
        self.partage.lire()
    }

    /// Vrai quand le flux capture.
    pub fn ouvert(&self) -> bool {
        self.partage.ouvert.load(Ordering::Acquire)
    }

    /// Raison de l'échec d'ouverture (périphérique introuvable, flux interrompu...), s'il y en a une.
    pub fn erreur(&self) -> Option<String> {
        self.partage
            .erreur
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl Drop for EntreeAudio {
    fn drop(&mut self) {
        self.arret.store(true, Ordering::Release);
    }
}

/// Registre des entrées ouvertes, par nom de périphérique. Les entrées sont partagées entre les
/// nœuds qui demandent le même périphérique ; un `Weak` les laisse s'arrêter quand plus personne
/// ne les utilise.
static REGISTRE: Mutex<Vec<(String, Weak<EntreeAudio>)>> = Mutex::new(Vec::new());

/// Entrée audio pour `peripherique` (nom tel que listé par [`peripheriques`], vide : entrée par
/// défaut du système). Démarre le flux au premier appel, puis le partage tant qu'il est utilisé.
pub fn partage(peripherique: &str) -> Arc<EntreeAudio> {
    let mut registre = REGISTRE.lock().unwrap_or_else(|e| e.into_inner());
    registre.retain(|(_, w)| w.strong_count() > 0);
    // Une entrée en échec (ni ouverte ni en cours d'ouverture) n'est pas partagée : l'appelant
    // obtient une nouvelle tentative d'ouverture.
    if let Some(entree) = registre
        .iter()
        .filter(|(n, _)| n == peripherique)
        .find_map(|(_, w)| w.upgrade())
        .filter(|e| e.ouvert() || e.erreur().is_none())
    {
        return entree;
    }
    registre.retain(|(n, _)| n != peripherique);
    let entree = Arc::new(EntreeAudio::demarrer(peripherique.to_string()));
    registre.push((peripherique.to_string(), Arc::downgrade(&entree)));
    entree
}

/// Délai minimal entre deux énumérations des périphériques.
const DELAI_PERIPHERIQUES: Duration = Duration::from_secs(5);

/// Dernière énumération des périphériques. `liste` reste `None` tant qu'aucune n'a abouti.
struct CachePeripheriques {
    liste: Option<Vec<String>>,
    maj: Option<Instant>,
    en_cours: bool,
}

static CACHE_PERIPHERIQUES: Mutex<CachePeripheriques> =
    Mutex::new(CachePeripheriques { liste: None, maj: None, en_cours: false });

/// Périphériques proposés sur cette machine : [`SORTIE_SYSTEME`] en tête, puis (Linux) les sources
/// monitor PulseAudio / PipeWire, puis les entrées cpal. Une liste vide n'est jamais renvoyée :
/// la sortie système y figure toujours.
///
/// N'attend jamais l'énumération : renvoie la dernière liste connue (la sortie système seule
/// avant la première), et, si elle a plus de [`DELAI_PERIPHERIQUES`], relance l'énumération dans
/// un thread de fond, une seule à la fois. Un serveur audio qui ne répond pas ne bloque donc pas
/// le thread d'interface.
pub fn peripheriques() -> Vec<String> {
    let mut cache = CACHE_PERIPHERIQUES.lock().unwrap_or_else(|e| e.into_inner());
    if !cache.en_cours && cache.maj.is_none_or(|t| t.elapsed() >= DELAI_PERIPHERIQUES) {
        cache.en_cours = true;
        thread::spawn(actualiser_peripheriques);
    }
    cache.liste.clone().unwrap_or_else(|| composer_liste(Vec::new(), Vec::new()))
}

/// Corps du thread de fond de [`peripheriques`] : énumère puis publie la liste dans le cache.
fn actualiser_peripheriques() {
    let entrees = match cpal::default_host().input_devices() {
        Ok(it) => it.map(|d| nom_du_peripherique(&d)).collect(),
        Err(_) => Vec::new(),
    };
    let liste = composer_liste(moniteurs(), entrees);
    let mut cache = CACHE_PERIPHERIQUES.lock().unwrap_or_else(|e| e.into_inner());
    cache.liste = Some(liste);
    cache.maj = Some(Instant::now());
    cache.en_cours = false;
}

/// Sources monitor de PulseAudio (Linux seulement ; vide ailleurs ou si le serveur ne répond pas).
#[cfg(target_os = "linux")]
fn moniteurs() -> Vec<String> {
    pulse::moniteurs().unwrap_or_default()
}

#[cfg(not(target_os = "linux"))]
fn moniteurs() -> Vec<String> {
    Vec::new()
}

fn nom_du_peripherique(d: &cpal::Device) -> String {
    d.description()
        .map(|desc| desc.name().to_string())
        .unwrap_or_default()
}

/// Corps du thread : ouvre le flux, puis analyse les blocs jusqu'à l'arrêt.
fn executer(peripherique: &str, partage: Arc<Partage>, arret: Arc<AtomicBool>) {
    let (flux, rx, frequence) = match ouvrir(peripherique, &partage) {
        Ok(ouvert) => ouvert,
        Err(e) => {
            partage.signaler_erreur(e);
            return;
        }
    };
    if let Some(flux) = flux.as_ref()
        && let Err(e) = flux.play()
    {
        partage.signaler_erreur(format!("démarrage du flux audio impossible : {e}"));
        return;
    }
    partage.ouvert.store(true, Ordering::Release);
    let mut analyseur = Analyseur::new(frequence);
    while !arret.load(Ordering::Acquire) {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(bloc) => {
                if let Some(mesure) = analyseur.pousser(&bloc) {
                    partage.publier(&Instantane::depuis_mesure(&mesure));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    partage.ouvert.store(false, Ordering::Release);
    // `flux` est lâché ici : la capture s'arrête.
}

/// Flux cpal (absent pour une capture PulseAudio, qui a son propre thread), récepteur des blocs
/// mono, fréquence d'échantillonnage.
type Ouverture = (Option<cpal::Stream>, mpsc::Receiver<Vec<f32>>, u32);

fn ouvrir(peripherique: &str, partage: &Arc<Partage>) -> Result<Ouverture, String> {
    match source_de(peripherique) {
        Source::SortieSysteme => ouvrir_sortie_systeme(partage),
        Source::Moniteur(nom) => ouvrir_pulse(&nom, partage),
        Source::EntreeDefaut => {
            let appareil = cpal::default_host()
                .default_input_device()
                .ok_or("aucune entrée audio par défaut")?;
            let config = appareil
                .default_input_config()
                .map_err(|e| format!("configuration d'entrée : {e}"))?;
            flux_cpal(&appareil, config, partage)
        }
        Source::Entree(nom) => {
            let appareil = cpal::default_host()
                .input_devices()
                .map_err(|e| format!("liste des entrées audio impossible : {e}"))?
                .find(|d| nom_du_peripherique(d) == nom)
                .ok_or_else(|| format!("périphérique d'entrée introuvable : {nom}"))?;
            let config = appareil
                .default_input_config()
                .map_err(|e| format!("configuration d'entrée : {e}"))?;
            flux_cpal(&appareil, config, partage)
        }
    }
}

/// Son joué par la machine. Sous Linux : le monitor du sink par défaut (PulseAudio / PipeWire).
#[cfg(target_os = "linux")]
fn ouvrir_sortie_systeme(partage: &Arc<Partage>) -> Result<Ouverture, String> {
    ouvrir_pulse(pulse::MONITEUR_SYSTEME, partage)
}

/// Son joué par la machine. Sous Windows : loopback WASAPI de la sortie par défaut, obtenu en
/// ouvrant un flux d'entrée sur le périphérique de sortie (fait par cpal).
#[cfg(not(target_os = "linux"))]
fn ouvrir_sortie_systeme(partage: &Arc<Partage>) -> Result<Ouverture, String> {
    let appareil = cpal::default_host()
        .default_output_device()
        .ok_or("aucune sortie audio par défaut")?;
    let config = appareil
        .default_output_config()
        .map_err(|e| format!("configuration de la sortie : {e}"))?;
    flux_cpal(&appareil, config, partage)
}

/// Capture PulseAudio d'une source (sous Linux). Un thread lit le flux et alimente le canal.
#[cfg(target_os = "linux")]
fn ouvrir_pulse(source: &str, partage: &Arc<Partage>) -> Result<Ouverture, String> {
    let flux = pulse::ouvrir(source)?;
    let (tx, rx) = mpsc::sync_channel::<Vec<f32>>(BLOCS_EN_ATTENTE);
    let p = partage.clone();
    thread::Builder::new()
        .name("projekt-audio-pulse".into())
        .spawn(move || {
            if let Err(e) = pulse::lire(flux, tx) {
                p.signaler_erreur(e);
            }
        })
        .map_err(|e| format!("thread de capture impossible : {e}"))?;
    Ok((None, rx, pulse::FREQUENCE))
}

#[cfg(not(target_os = "linux"))]
fn ouvrir_pulse(source: &str, _partage: &Arc<Partage>) -> Result<Ouverture, String> {
    Err(format!("« {source} » : les sources PulseAudio n'existent que sous Linux"))
}

/// Flux cpal sur `appareil` (entrée, ou sortie pour le loopback), avec la configuration donnée.
fn flux_cpal(
    appareil: &cpal::Device,
    config: cpal::SupportedStreamConfig,
    partage: &Arc<Partage>,
) -> Result<Ouverture, String> {
    let frequence = config.sample_rate();
    let canaux = usize::from(config.channels()).max(1);
    let format = config.sample_format();
    let config: cpal::StreamConfig = config.into();
    let (tx, rx) = mpsc::sync_channel::<Vec<f32>>(BLOCS_EN_ATTENTE);
    let flux = match format {
        SampleFormat::F32 => construire::<f32>(appareil, &config, canaux, tx, partage.clone()),
        SampleFormat::I16 => construire::<i16>(appareil, &config, canaux, tx, partage.clone()),
        SampleFormat::U16 => construire::<u16>(appareil, &config, canaux, tx, partage.clone()),
        SampleFormat::I32 => construire::<i32>(appareil, &config, canaux, tx, partage.clone()),
        autre => Err(format!("format d'échantillon non géré : {autre:?}")),
    }?;
    Ok((Some(flux), rx, frequence))
}

fn construire<T>(
    appareil: &cpal::Device,
    config: &cpal::StreamConfig,
    canaux: usize,
    tx: SyncSender<Vec<f32>>,
    partage: Arc<Partage>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    // Ces deux closures sont appelées par cpal ; elles n'attendent jamais.
    let donnees = move |bloc: &[T], _: &cpal::InputCallbackInfo| {
        let mono: Vec<f32> = bloc
            .chunks(canaux)
            .map(|c| c.iter().map(|&s| f32::from_sample(s)).sum::<f32>() / c.len() as f32)
            .collect();
        // Canal plein : le bloc est jeté plutôt que d'attendre l'analyse.
        let _ = tx.try_send(mono);
    };
    let erreur =
        move |e: cpal::Error| partage.signaler_erreur(format!("flux audio interrompu : {e}"));
    appareil
        .build_input_stream(config.clone(), donnees, erreur, None)
        .map_err(|e| format!("ouverture du flux audio impossible : {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partage_publie_et_lit_sans_verrou() {
        let p = Partage::new();
        let i = Instantane {
            basses: 0.5,
            niveau: 0.25,
            attaque_aigus: 1.0,
            ..Default::default()
        };
        p.publier(&i);
        assert_eq!(p.lire(), i);
    }

    #[test]
    fn peripheriques_repond_tout_de_suite_meme_si_l_enumeration_est_lente() {
        // L'énumération tourne dans un thread de fond : le premier appel ne l'attend pas et
        // propose la sortie système, même si PulseAudio ne répond pas.
        let debut = Instant::now();
        let liste = peripheriques();
        assert!(debut.elapsed() < Duration::from_secs(2), "appel bloquant");
        assert_eq!(liste.first().map(String::as_str), Some(SORTIE_SYSTEME));
        // Deuxième appel immédiat : la liste en cache est servie, sans nouvelle énumération.
        let debut = Instant::now();
        assert!(!peripheriques().is_empty());
        assert!(debut.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn nom_de_peripherique_designe_sa_source() {
        assert_eq!(source_de(""), Source::EntreeDefaut);
        assert_eq!(source_de(SORTIE_SYSTEME), Source::SortieSysteme);
        assert_eq!(
            source_de("alsa_output.pci-0000_00_1f.3.hdmi-stereo.monitor"),
            Source::Moniteur("alsa_output.pci-0000_00_1f.3.hdmi-stereo.monitor".into())
        );
        assert_eq!(
            source_de("Microphone (USB)"),
            Source::Entree("Microphone (USB)".into())
        );
    }

    #[test]
    fn liste_commence_par_la_sortie_systeme_sans_doublon() {
        let liste = composer_liste(
            vec!["x.monitor".into(), "Micro".into()],
            vec!["Micro".into(), "Carte".into()],
        );
        assert_eq!(liste, [SORTIE_SYSTEME, "x.monitor", "Micro", "Carte"]);
        assert_eq!(composer_liste(vec![], vec![]), [SORTIE_SYSTEME]);
    }

    #[test]
    fn peripherique_inconnu_signale_une_erreur_et_rend_zeros() {
        let entree = partage("projekt-test-introuvable-42");
        // Le thread échoue vite ; on attend brièvement son verdict.
        for _ in 0..100 {
            if entree.erreur().is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!entree.ouvert());
        assert_eq!(entree.instantane(), Instantane::default());
    }
}
