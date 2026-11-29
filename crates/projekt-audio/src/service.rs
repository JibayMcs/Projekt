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
use std::collections::HashSet;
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

/// Ancien nom technique de la sortie système sous Linux (monitor PulseAudio du sink par défaut),
/// enregistré par les projets antérieurs : il désigne la même sortie que [`SORTIE_SYSTEME`].
const MONITEUR_PAR_DEFAUT: &str = "@DEFAULT_MONITOR@";

/// Source désignée par un nom de périphérique (vide : entrée par défaut du système).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Source {
    EntreeDefaut,
    /// Entrée cpal, nommée comme dans [`peripheriques`].
    Entree(String),
    SortieSysteme,
    /// Source monitor PulseAudio désignée par son ancien nom technique (« xxx.monitor »), encore
    /// reconnue pour les projets déjà enregistrés.
    Moniteur(String),
    /// Sortie précise captée en loopback, nommée « sortie : <nom> » dans [`peripheriques`].
    SortieLoopback(String),
}

/// Préfixe des sorties précises dans [`peripheriques`].
pub const PREFIXE_SORTIE: &str = "sortie : ";

/// Catégorie d'un périphérique proposé, pour l'interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Genre {
    /// Entrée (micro, ligne, mélangeur...).
    Entree,
    /// Sortie précise captée en loopback (« sortie : <nom> »).
    SortieLoopback,
    /// La sortie par défaut de la machine ([`SORTIE_SYSTEME`]).
    SortieSysteme,
}

/// Catégorie du périphérique `nom` (un ancien nom « xxx.monitor » compte comme sortie).
pub fn genre_de(nom: &str) -> Genre {
    match source_de(nom) {
        Source::SortieSysteme => Genre::SortieSysteme,
        Source::SortieLoopback(_) | Source::Moniteur(_) => Genre::SortieLoopback,
        Source::EntreeDefaut | Source::Entree(_) => Genre::Entree,
    }
}

/// Nom proposé pour la sortie `nom`.
fn nom_de_sortie(nom: &str) -> String {
    format!("{PREFIXE_SORTIE}{nom}")
}

/// Vrai pour un nom de source monitor PulseAudio (sortie système ou monitor d'un sink donné).
/// Testable sur toute plateforme ; la capture n'existe que sous Linux.
fn est_moniteur(nom: &str) -> bool {
    nom == MONITEUR_PAR_DEFAUT || nom.ends_with(".monitor")
}

fn source_de(nom: &str) -> Source {
    if nom.is_empty() {
        Source::EntreeDefaut
    } else if nom == SORTIE_SYSTEME {
        Source::SortieSysteme
    } else if let Some(sortie) = nom.strip_prefix(PREFIXE_SORTIE) {
        Source::SortieLoopback(sortie.to_string())
    } else if est_moniteur(nom) {
        Source::Moniteur(nom.to_string())
    } else {
        Source::Entree(nom.to_string())
    }
}

/// Liste proposée : la sortie système en tête, puis les sorties précises (« sortie : <nom> »),
/// puis les entrées cpal. `noms_sorties` : noms affichés déjà distincts (voir [`nommer`]). Une
/// entrée répétée n'apparaît qu'une fois.
fn composer_liste(noms_sorties: Vec<String>, entrees: Vec<String>) -> Vec<String> {
    let mut liste = vec![SORTIE_SYSTEME.to_string()];
    let sorties = noms_sorties.iter().map(|n| nom_de_sortie(n));
    for nom in sorties.chain(entrees) {
        if !liste.contains(&nom) {
            liste.push(nom);
        }
    }
    liste
}

/// Nom affiché de chaque sortie, à partir de sa description, dans le même ordre. Deux sorties de
/// même description restent distinctes : la première garde le nom, la suivante devient « <nom> (2) »,
/// puis « (3) ». Le rang suit l'ordre donné ; sur Linux, c'est l'ordre des noms de source, stable
/// d'une énumération à l'autre, pour qu'une même sortie garde son nom.
fn nommer(descriptions: &[String]) -> Vec<String> {
    let mut utilises = HashSet::new();
    descriptions
        .iter()
        .map(|description| {
            let mut nom = description.clone();
            let mut rang = 1;
            while !utilises.insert(nom.clone()) {
                rang += 1;
                nom = format!("{description} ({rang})");
            }
            nom
        })
        .collect()
}

/// Descriptions des sorties `(source, description)`, dans le même ordre.
fn descriptions(sorties: &[(String, String)]) -> Vec<String> {
    sorties.iter().map(|(_, description)| description.clone()).collect()
}

/// Rang, dans `sorties` (`(source, description)`), de la sortie dont le nom affiché (sans
/// préfixe) est `nom`.
fn index_sortie(nom: &str, sorties: &[(String, String)]) -> Option<usize> {
    nommer(&descriptions(sorties)).iter().position(|n| n == nom)
}

/// Nom de la liste (« sortie : <nom> ») désignant la source `source` enregistrée par un projet :
/// ancien nom de monitor (« xxx.monitor »), ou [`MONITEUR_PAR_DEFAUT`] pour la sortie système.
/// `None` si cette sortie n'est pas proposée.
fn nom_affiche_dans(source: &str, sorties: &[(String, String)]) -> Option<String> {
    if source == MONITEUR_PAR_DEFAUT {
        return Some(SORTIE_SYSTEME.to_string());
    }
    let rang = sorties.iter().position(|(moniteur, _)| moniteur == source)?;
    Some(nom_de_sortie(&nommer(&descriptions(sorties))[rang]))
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
    /// Sorties de la dernière énumération, `(source, description)` (voir [`sorties_brutes`]).
    sorties: Vec<(String, String)>,
    maj: Option<Instant>,
    en_cours: bool,
}

static CACHE_PERIPHERIQUES: Mutex<CachePeripheriques> = Mutex::new(CachePeripheriques {
    liste: None,
    sorties: Vec::new(),
    maj: None,
    en_cours: false,
});

/// Périphériques proposés sur cette machine : [`SORTIE_SYSTEME`] en tête, puis les sorties
/// précises sous la forme « sortie : <nom> » (Windows : sorties WASAPI ; Linux : monitors des sinks
/// PulseAudio / PipeWire ; deux sorties de même description reçoivent un suffixe « (2) »), puis les
/// entrées cpal. Une liste vide n'est jamais renvoyée :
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

/// Comme [`peripheriques`], avec la catégorie de chaque périphérique.
pub fn peripheriques_par_genre() -> Vec<(String, Genre)> {
    peripheriques()
        .into_iter()
        .map(|nom| {
            let genre = genre_de(&nom);
            (nom, genre)
        })
        .collect()
}

/// Corps du thread de fond de [`peripheriques`] : énumère puis publie la liste dans le cache.
fn actualiser_peripheriques() {
    let sorties = sorties_brutes().unwrap_or_default();
    let entrees = match cpal::default_host().input_devices() {
        Ok(it) => it.map(|d| nom_du_peripherique(&d)).collect(),
        Err(_) => Vec::new(),
    };
    let liste = composer_liste(nommer(&descriptions(&sorties)), entrees);
    let mut cache = CACHE_PERIPHERIQUES.lock().unwrap_or_else(|e| e.into_inner());
    cache.liste = Some(liste);
    cache.sorties = sorties;
    cache.maj = Some(Instant::now());
    cache.en_cours = false;
}

/// Nom affiché (« sortie : <nom> ») de la source `nom` enregistrée dans un projet, pour un ancien
/// nom de monitor (« xxx.monitor », « @DEFAULT_MONITOR@ ») d'une sortie que [`peripheriques`]
/// propose. `None` si ce nom ne désigne aucune sortie connue. Un nom déjà proposé n'est pas traduit
/// ici : c'est à l'appelant de le reconnaître.
pub fn nom_affiche(nom: &str) -> Option<String> {
    let cache = CACHE_PERIPHERIQUES.lock().unwrap_or_else(|e| e.into_inner());
    nom_affiche_dans(nom, &cache.sorties)
}

/// Sorties de la machine, sous forme `(source de capture, description)`, dans l'ordre de leur liste.
/// Linux : les monitors des sinks PulseAudio / PipeWire, triés par source pour rester stables.
/// Ailleurs : les périphériques de sortie cpal, captés en loopback (source et description : leur nom).
#[cfg(target_os = "linux")]
fn sorties_brutes() -> Result<Vec<(String, String)>, String> {
    let mut sorties = pulse::moniteurs()?;
    sorties.sort();
    Ok(sorties)
}

#[cfg(not(target_os = "linux"))]
fn sorties_brutes() -> Result<Vec<(String, String)>, String> {
    let sorties = cpal::default_host()
        .output_devices()
        .map_err(|e| format!("liste des sorties audio impossible : {e}"))?;
    Ok(sorties
        .map(|d| {
            let nom = nom_du_peripherique(&d);
            (nom.clone(), nom)
        })
        .collect())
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
        Source::SortieLoopback(nom) => ouvrir_sortie(&nom, partage),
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

/// Sortie précise en loopback, désignée par son nom affiché (voir [`nommer`]). Sous Linux : le
/// monitor du sink correspondant.
#[cfg(target_os = "linux")]
fn ouvrir_sortie(nom: &str, partage: &Arc<Partage>) -> Result<Ouverture, String> {
    let sorties = sorties_brutes().map_err(|e| format!("sortie « {nom} » : {e}"))?;
    let rang = index_sortie(nom, &sorties)
        .ok_or_else(|| format!("périphérique de sortie introuvable : {nom}"))?;
    ouvrir_pulse(&sorties[rang].0, partage)
}

/// Sortie précise en loopback, désignée par son nom affiché (voir [`nommer`]). Sous Windows : flux
/// d'entrée cpal construit sur le périphérique de sortie correspondant (loopback WASAPI).
#[cfg(not(target_os = "linux"))]
fn ouvrir_sortie(nom: &str, partage: &Arc<Partage>) -> Result<Ouverture, String> {
    let appareils: Vec<cpal::Device> = cpal::default_host()
        .output_devices()
        .map_err(|e| format!("liste des sorties audio impossible : {e}"))?
        .collect();
    let sorties: Vec<(String, String)> = appareils
        .iter()
        .map(|d| {
            let nom = nom_du_peripherique(d);
            (nom.clone(), nom)
        })
        .collect();
    let rang = index_sortie(nom, &sorties)
        .ok_or_else(|| format!("périphérique de sortie introuvable : {nom}"))?;
    let appareil = &appareils[rang];
    let config = appareil
        .default_output_config()
        .map_err(|e| format!("configuration de la sortie « {nom} » : {e}"))?;
    flux_cpal(appareil, config, partage)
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
            source_de("sortie : Speakers (BEHRINGER UMC 404HD 192k)"),
            Source::SortieLoopback("Speakers (BEHRINGER UMC 404HD 192k)".into())
        );
        assert_eq!(
            source_de("Microphone (USB)"),
            Source::Entree("Microphone (USB)".into())
        );
    }

    #[test]
    fn liste_commence_par_la_sortie_systeme_sans_doublon() {
        let liste = composer_liste(
            vec!["HDMI".into(), "Speakers".into()],
            vec!["Micro".into(), "Carte".into(), "Micro".into()],
        );
        assert_eq!(
            liste,
            [SORTIE_SYSTEME, "sortie : HDMI", "sortie : Speakers", "Micro", "Carte"]
        );
        assert_eq!(composer_liste(vec![], vec![]), [SORTIE_SYSTEME]);
    }

    #[test]
    fn sorties_de_meme_description_restent_distinctes() {
        // Deux cartes identiques : la seconde garde son rang, avec un suffixe stable.
        let noms = nommer(&["HDMI".into(), "Speakers".into(), "HDMI".into(), "HDMI".into()]);
        assert_eq!(noms, ["HDMI", "Speakers", "HDMI (2)", "HDMI (3)"]);
        let liste = composer_liste(noms, vec![]);
        assert_eq!(
            liste,
            [
                SORTIE_SYSTEME,
                "sortie : HDMI",
                "sortie : Speakers",
                "sortie : HDMI (2)",
                "sortie : HDMI (3)"
            ]
        );
        // Un suffixe déjà pris par une vraie description n'est pas réutilisé.
        assert_eq!(nommer(&["X (2)".into(), "X".into(), "X".into()]), ["X (2)", "X", "X (3)"]);
    }

    #[test]
    fn chaque_sortie_de_meme_description_resout_son_propre_sink() {
        let sorties = vec![
            ("alsa_output.hdmi-a.monitor".to_string(), "HDMI".to_string()),
            ("alsa_output.usb.monitor".to_string(), "Carte USB".to_string()),
            ("alsa_output.hdmi-b.monitor".to_string(), "HDMI".to_string()),
        ];
        assert_eq!(index_sortie("HDMI", &sorties), Some(0));
        assert_eq!(index_sortie("HDMI (2)", &sorties), Some(2));
        assert_eq!(index_sortie("Carte USB", &sorties), Some(1));
        assert_eq!(index_sortie("HDMI (3)", &sorties), None);
        // Le nom affiché d'un ancien monitor pointe vers le bon rang.
        assert_eq!(
            nom_affiche_dans("alsa_output.hdmi-b.monitor", &sorties).as_deref(),
            Some("sortie : HDMI (2)")
        );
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

    #[test]
    fn genres_des_peripheriques() {
        assert_eq!(genre_de(SORTIE_SYSTEME), Genre::SortieSysteme);
        assert_eq!(genre_de("sortie : HDMI"), Genre::SortieLoopback);
        assert_eq!(genre_de("x.monitor"), Genre::SortieLoopback);
        assert_eq!(genre_de("@DEFAULT_MONITOR@"), Genre::SortieLoopback);
        assert_eq!(genre_de("Micro"), Genre::Entree);
        assert_eq!(genre_de(""), Genre::Entree);
    }

    #[test]
    fn ancien_nom_de_moniteur_reste_reconnu_et_affiche_sa_sortie() {
        let sorties = vec![
            ("alsa_output.hdmi.monitor".to_string(), "HDMI".to_string()),
            ("alsa_output.usb.monitor".to_string(), "Carte USB".to_string()),
        ];
        // Un ancien nom reste capté par sa source, et s'affiche comme l'entrée de la liste.
        assert_eq!(
            source_de("alsa_output.usb.monitor"),
            Source::Moniteur("alsa_output.usb.monitor".into())
        );
        assert_eq!(
            nom_affiche_dans("alsa_output.usb.monitor", &sorties).as_deref(),
            Some("sortie : Carte USB")
        );
        assert_eq!(
            nom_affiche_dans("alsa_output.hdmi.monitor", &sorties).as_deref(),
            Some("sortie : HDMI")
        );
        // L'ancienne sortie système se confond avec la sortie système.
        assert_eq!(nom_affiche_dans("@DEFAULT_MONITOR@", &sorties).as_deref(), Some(SORTIE_SYSTEME));
        // Une sortie débranchée n'est pas résolue : elle reste « indisponible » côté interface.
        assert_eq!(nom_affiche_dans("alsa_output.absent.monitor", &sorties), None);
        assert_eq!(nom_affiche_dans("Débranchée", &sorties), None);
    }

    #[test]
    fn sortie_absente_donne_une_erreur_lisible() {
        let entree = partage("sortie : projekt-test-absente-42");
        for _ in 0..300 {
            if entree.erreur().is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!entree.ouvert());
        assert!(entree.erreur().is_some());
    }
}
