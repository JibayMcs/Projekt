//! Lecteur vidéo : le décodage tourne dans un fil dédié, jamais dans celui qui appelle.
//!
//! Le fil ouvre le fichier (NVDEC, VAAPI, D3D11VA ou logiciel, voir [`HwBackend`]), décode
//! en NV12 et pousse les images dans une file **bornée** : quand elle est pleine, le fil
//! attend. L'appelant ne fait que demander « l'image à la position `t` » avec
//! [`Lecteur::avancer_vers`] : il lit la file sans jamais décoder lui-même.
//!
//! Deux façons de s'en servir :
//! - **libre** (`attente = None`) : on prend ce qui est déjà prêt, sans jamais bloquer ;
//! - **calé** (`attente = Some(délai)`) : l'appel attend l'image voulue, donc le résultat
//!   ne dépend que de `t` (même position, même image), pas de la vitesse de la machine.
//!
//! L'image voulue à la position `t` est celle dont l'horodatage est le plus grand parmi
//! ceux inférieurs ou égaux à `t` (la première image si `t` précède tout le flux). Un saut
//! en arrière, ou un grand saut en avant, déclenche un `seek` dans le fil.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError, channel, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::decoder::{DecoderOptions, StreamInfo, VideoDecoder};
use crate::{FrameFormat, HwBackend, VideoFrame};

/// Images décodées d'avance au plus (taille de la file bornée).
pub const CAPACITE_FILE: usize = 6;
/// Tolérance sur les comparaisons d'horodatages (secondes).
const EPS: f64 = 1e-3;
/// Au-delà de cet écart en avant, on saute (seek) plutôt que de tout décoder.
const SAUT: f64 = 2.0;

enum Commande {
    Chercher { generation: u64, position: f64 },
}

enum Message {
    Ouvert(Box<StreamInfo>),
    Image { generation: u64, image: Box<VideoFrame> },
    Fin { generation: u64 },
    Erreur(String),
}

/// Lecteur d'un fichier vidéo, côté appelant (voir le module).
pub struct Lecteur {
    commandes: Sender<Commande>,
    messages: Receiver<Message>,
    arret: Arc<AtomicBool>,
    fil: Option<JoinHandle<()>>,
    generation: u64,
    info: Option<StreamInfo>,
    erreur: Option<String>,
    courante: Option<VideoFrame>,
    suivante: Option<VideoFrame>,
    /// Le flux est fini pour la génération courante.
    fin: bool,
    /// Un seek est demandé et sa première image n'est pas encore arrivée.
    seek_en_cours: bool,
    /// Horodatage de la première image du fichier (un seek en arrière n'irait pas plus tôt).
    premier_pts: Option<f64>,
    /// Images décodées depuis l'ouverture (pour mesurer la cadence de décodage).
    decodees: u64,
}

impl Lecteur {
    /// Lance le fil, qui ouvre `chemin` avec l'accélérateur demandé (repli logiciel permis).
    /// Rend la main tout de suite : l'ouverture (jusqu'à plusieurs centaines de ms avec
    /// NVDEC) se fait dans le fil.
    pub fn ouvrir(chemin: PathBuf, hw: HwBackend) -> Lecteur {
        let (cmd_tx, cmd_rx) = channel();
        let (msg_tx, msg_rx) = sync_channel(CAPACITE_FILE);
        let arret = Arc::new(AtomicBool::new(false));
        let arret_fil = arret.clone();
        let fil = std::thread::Builder::new()
            .name("projekt-video".into())
            .spawn(move || travail(chemin, hw, cmd_rx, msg_tx, arret_fil))
            .ok();
        Lecteur {
            commandes: cmd_tx,
            messages: msg_rx,
            arret,
            fil,
            generation: 0,
            info: None,
            erreur: None,
            courante: None,
            suivante: None,
            fin: false,
            seek_en_cours: false,
            premier_pts: None,
            decodees: 0,
        }
    }

    /// Description du flux, une fois le fichier ouvert.
    pub fn info(&self) -> Option<&StreamInfo> {
        self.info.as_ref()
    }

    /// Message d'erreur (ouverture ou décodage impossible).
    pub fn erreur(&self) -> Option<&str> {
        self.erreur.as_deref()
    }

    /// Vrai tant que le fichier n'est ni ouvert ni en erreur.
    pub fn en_ouverture(&self) -> bool {
        self.info.is_none() && self.erreur.is_none()
    }

    /// Durée du flux en secondes (0 tant qu'elle est inconnue).
    pub fn duree(&self) -> f64 {
        self.info.as_ref().map_or(0.0, |i| i.duration)
    }

    /// Image actuellement choisie.
    pub fn courante(&self) -> Option<&VideoFrame> {
        self.courante.as_ref()
    }

    /// Nombre d'images décodées (et reçues dans la file) depuis l'ouverture.
    pub fn decodees(&self) -> u64 {
        self.decodees
    }

    fn traiter(&mut self, m: Message) {
        match m {
            Message::Ouvert(i) => self.info = Some(*i),
            Message::Erreur(e) => self.erreur = Some(e),
            Message::Fin { generation } if generation == self.generation => self.fin = true,
            Message::Image { generation, image } if generation == self.generation => {
                self.decodees += 1;
                self.seek_en_cours = false;
                if self.premier_pts.is_none() && generation == 0 {
                    self.premier_pts = image.pts_secondes;
                }
                self.suivante = Some(*image);
            }
            // Image ou fin d'une génération périmée (avant un seek) : ignorée.
            Message::Image { .. } | Message::Fin { .. } => {}
        }
    }

    fn chercher(&mut self, position: f64) {
        self.generation += 1;
        self.suivante = None;
        self.fin = false;
        self.seek_en_cours = true;
        let _ = self.commandes.send(Commande::Chercher { generation: self.generation, position });
    }

    /// Choisit l'image à la position `position` (secondes). `attente` : `None` pour ne
    /// jamais bloquer, `Some(délai)` pour attendre l'image voulue (mode calé). Renvoie
    /// vrai si l'image courante a changé.
    pub fn avancer_vers(&mut self, position: f64, attente: Option<Duration>) -> bool {
        let limite = attente.map(|d| Instant::now() + d);
        let mut change = false;

        // Un saut est-il nécessaire ? Pas tant qu'un seek précédent n'a pas abouti.
        if !self.seek_en_cours && self.erreur.is_none() {
            let derniere = self.suivante.as_ref().or(self.courante.as_ref()).and_then(|f| f.pts_secondes);
            let cible_arriere = self.courante.as_ref().and_then(|f| f.pts_secondes).is_some_and(|p| {
                position < p - EPS && self.premier_pts.is_none_or(|premier| p > premier + EPS)
            });
            let cible_avant = match derniere {
                Some(p) => position > p + SAUT,
                None => self.info.is_some() && self.courante.is_none() && position > SAUT,
            };
            if cible_arriere || cible_avant {
                self.chercher(position);
            }
        }

        loop {
            if self.suivante.is_none() {
                // Reçoit sans bloquer ce qui est prêt.
                match self.messages.try_recv() {
                    Ok(m) => {
                        self.traiter(m);
                        continue;
                    }
                    Err(_) => {
                        // Rien de prêt : en mode calé on attend, sauf fin de flux ou erreur.
                        let attendre = limite.is_some() && !self.fin && self.erreur.is_none();
                        let reste = limite.map(|l| l.saturating_duration_since(Instant::now()));
                        if !attendre || reste.is_none_or(|r| r.is_zero()) {
                            break;
                        }
                        match self.messages.recv_timeout(reste.unwrap()) {
                            Ok(m) => {
                                self.traiter(m);
                                continue;
                            }
                            Err(RecvTimeoutError::Timeout) => break,
                            Err(RecvTimeoutError::Disconnected) => {
                                if self.erreur.is_none() {
                                    self.erreur = Some("le fil de décodage s'est arrêté".into());
                                }
                                break;
                            }
                        }
                    }
                }
            }
            if let Some(s) = &self.suivante {
                // Une image sans horodatage est montrée dès qu'elle arrive.
                if s.pts_secondes.is_none_or(|p| p <= position + EPS) {
                    self.courante = self.suivante.take();
                    change = true;
                    continue;
                }
            }
            break;
        }

        // Aucune image avant la position (début du flux) : la première fait foi.
        if self.courante.is_none()
            && let Some(s) = self.suivante.take()
        {
            self.courante = Some(s);
            change = true;
        }
        change
    }
}

impl Drop for Lecteur {
    fn drop(&mut self) {
        // Le fil s'arrête de lui-même : on ne l'attend pas (la fermeture d'un décodeur
        // matériel peut prendre du temps et ne doit pas bloquer le rendu).
        self.arret.store(true, Ordering::Relaxed);
        self.fil.take();
    }
}

/// Fil de décodage.
fn travail(chemin: PathBuf, hw: HwBackend, commandes: Receiver<Commande>, messages: SyncSender<Message>, arret: Arc<AtomicBool>) {
    let opts = DecoderOptions { hw, output: FrameFormat::Nv12, allow_software_fallback: true };
    let mut decodeur = match VideoDecoder::open(&chemin, opts) {
        Ok(d) => d,
        Err(e) => {
            let _ = messages.send(Message::Erreur(e.to_string()));
            return;
        }
    };
    let fps = decodeur.info().fps;
    let pas = if fps > 1.0 { 1.0 / fps } else { 1.0 / 30.0 };
    // Une position en arrière de la cible d'une marge d'images est livrée quand même : le
    // choix de la bonne image se fait côté appelant, sur des horodatages exacts.
    let marge = (3.0 * pas).max(0.1);
    if messages.send(Message::Ouvert(Box::new(decodeur.info().clone()))).is_err() {
        return;
    }

    let mut generation = 0u64;
    let mut cible: Option<f64> = None;
    let mut fin = false;
    let mut dernier_pts: Option<f64> = None;

    'boucle: loop {
        if arret.load(Ordering::Relaxed) {
            return;
        }
        // Commandes en attente ; à la fin du flux on attend une commande (ou l'arrêt).
        loop {
            let cmd = if fin {
                match commandes.recv_timeout(Duration::from_millis(10)) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => {
                        if arret.load(Ordering::Relaxed) {
                            return;
                        }
                        continue 'boucle;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                commandes.try_recv().ok()
            };
            match cmd {
                Some(Commande::Chercher { generation: g, position }) => {
                    match decodeur.seek(position) {
                        Ok(()) => {
                            generation = g;
                            cible = Some(position - marge);
                            fin = false;
                            dernier_pts = None;
                        }
                        Err(e) => {
                            let _ = messages.send(Message::Erreur(e.to_string()));
                            return;
                        }
                    }
                }
                None => break,
            }
        }

        match decodeur.advance() {
            Ok(true) => {
                let pts = decodeur.pts_courant().or_else(|| dernier_pts.map(|p| p + pas)).or(Some(0.0));
                dernier_pts = pts;
                if let (Some(c), Some(p)) = (cible, pts) {
                    if p < c {
                        continue; // avant la cible : écartée sans transfert ni conversion
                    }
                    cible = None;
                }
                match decodeur.convert() {
                    Ok(mut image) => {
                        image.pts_secondes = pts;
                        let m = Message::Image { generation, image: Box::new(image) };
                        match envoyer(m, &messages, &commandes, &arret) {
                            Envoi::Ok => {}
                            Envoi::Arret => return,
                            Envoi::Interrompu(Commande::Chercher { generation: g, position }) => {
                                // Seek demandé pendant l'attente : on l'applique tout de suite.
                                match decodeur.seek(position) {
                                    Ok(()) => {
                                        generation = g;
                                        cible = Some(position - marge);
                                        fin = false;
                                        dernier_pts = None;
                                    }
                                    Err(e) => {
                                        let _ = messages.send(Message::Erreur(e.to_string()));
                                        return;
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => {
                        let _ = messages.send(Message::Erreur(e.to_string()));
                        return;
                    }
                }
            }
            Ok(false) => {
                fin = true;
                if let Envoi::Arret = envoyer(Message::Fin { generation }, &messages, &commandes, &arret) {
                    return;
                }
            }
            Err(e) => {
                let _ = messages.send(Message::Erreur(e.to_string()));
                return;
            }
        }
    }
}

enum Envoi {
    Ok,
    Arret,
    /// Une commande est arrivée pendant l'attente : le message n'est pas envoyé.
    Interrompu(Commande),
}

/// Pousse `m` dans la file bornée ; quand elle est pleine, attend de la place en
/// surveillant l'arrêt et les commandes.
fn envoyer(m: Message, messages: &SyncSender<Message>, commandes: &Receiver<Commande>, arret: &AtomicBool) -> Envoi {
    let mut m = m;
    loop {
        match messages.try_send(m) {
            Ok(()) => return Envoi::Ok,
            Err(TrySendError::Disconnected(_)) => return Envoi::Arret,
            Err(TrySendError::Full(rendu)) => m = rendu,
        }
        if arret.load(Ordering::Relaxed) {
            return Envoi::Arret;
        }
        match commandes.recv_timeout(Duration::from_millis(2)) {
            Ok(c) => return Envoi::Interrompu(c),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Envoi::Arret,
        }
    }
}
