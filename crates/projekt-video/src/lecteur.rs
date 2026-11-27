//! Lecteur vidéo : le décodage tourne dans un fil dédié, jamais dans celui qui appelle.
//!
//! Le fil ouvre le fichier (NVDEC, VAAPI, D3D11VA ou logiciel, voir [`HwBackend`]), décode
//! en NV12 (ou en `Yuv16` pour les vidéos larges : 10 bits, 4:2:2, 4:4:4) et pousse les images dans une file **bornée** : quand elle est pleine, le fil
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
/// Position de départ au-delà de laquelle on saute au lieu de décoder depuis le début.
const DEPART_DECALE: f64 = 0.5;

enum Commande {
    Chercher { generation: u64, position: f64 },
}

enum Message {
    Ouvert(Box<StreamInfo>),
    /// `tour` : numéro du tour de boucle du fil (0 au début, +1 à chaque reprise au début).
    Image { generation: u64, tour: u32, image: Box<VideoFrame> },
    Fin { generation: u64 },
    Erreur(String),
}

/// Lecteur d'un fichier vidéo, côté appelant (voir le module).
pub struct Lecteur {
    commandes: Sender<Commande>,
    messages: Receiver<Message>,
    arret: Arc<AtomicBool>,
    /// La lecture est en boucle : le fil reprend seul au début en fin de fichier.
    boucle: Arc<AtomicBool>,
    boucle_active: bool,
    fil: Option<JoinHandle<()>>,
    generation: u64,
    info: Option<StreamInfo>,
    erreur: Option<String>,
    courante: Option<VideoFrame>,
    suivante: Option<VideoFrame>,
    /// Tour de boucle de `suivante` et de `courante` (`None` : pas encore d'image depuis le
    /// dernier seek, toute image convient).
    suivante_tour: u32,
    tour_courant: Option<u32>,
    /// Le flux est fini pour la génération courante.
    fin: bool,
    /// Un seek est demandé et sa première image n'est pas encore arrivée.
    seek_en_cours: bool,
    /// Horodatage de la première image du fichier (un seek en arrière n'irait pas plus tôt).
    premier_pts: Option<f64>,
    /// Images décodées depuis l'ouverture (pour mesurer la cadence de décodage).
    decodees: u64,
    /// Sauts (seek) demandés depuis l'ouverture.
    sauts: u32,
}

impl Lecteur {
    /// Lance le fil, qui ouvre `chemin` avec l'accélérateur demandé (repli logiciel permis).
    /// Rend la main tout de suite : l'ouverture (jusqu'à plusieurs centaines de ms avec
    /// NVDEC) se fait dans le fil.
    pub fn ouvrir(chemin: PathBuf, hw: HwBackend) -> Lecteur {
        Self::ouvrir_avec(chemin, hw, false)
    }

    /// Comme [`ouvrir`](Self::ouvrir), avec l'export des vecteurs de mouvement si `mouvement`
    /// (décodage logiciel imposé, voir [`VideoFrame::mouvement`]).
    pub fn ouvrir_avec(chemin: PathBuf, hw: HwBackend, mouvement: bool) -> Lecteur {
        let (cmd_tx, cmd_rx) = channel();
        let (msg_tx, msg_rx) = sync_channel(CAPACITE_FILE);
        let arret = Arc::new(AtomicBool::new(false));
        let arret_fil = arret.clone();
        let boucle = Arc::new(AtomicBool::new(false));
        let boucle_fil = boucle.clone();
        let fil = std::thread::Builder::new()
            .name("projekt-video".into())
            .spawn(move || travail(chemin, hw, mouvement, cmd_rx, msg_tx, arret_fil, boucle_fil))
            .ok();
        Lecteur {
            commandes: cmd_tx,
            messages: msg_rx,
            arret,
            boucle,
            boucle_active: false,
            fil,
            generation: 0,
            info: None,
            erreur: None,
            courante: None,
            suivante: None,
            suivante_tour: 0,
            tour_courant: None,
            fin: false,
            seek_en_cours: false,
            premier_pts: None,
            decodees: 0,
            sauts: 0,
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

    /// Active ou non la boucle. En boucle, le fil de décodage repart du début à la fin du
    /// fichier sans attendre l'appelant : les premières images du tour suivant sont déjà dans la
    /// file quand la position revient au début, donc pas de saccade (pas de `seek` à ce moment).
    pub fn definir_boucle(&mut self, boucle: bool) {
        if boucle == self.boucle_active {
            return;
        }
        self.boucle_active = boucle;
        self.boucle.store(boucle, Ordering::Relaxed);
        // Le flux s'était déjà arrêté à la fin : on le relance (sinon la boucle n'aurait pas lieu).
        if boucle && self.fin && self.erreur.is_none() {
            self.chercher(0.0);
        }
    }

    /// Nombre de sauts (seek) demandés au décodeur depuis l'ouverture : une lecture continue,
    /// boucle comprise, n'en demande aucun.
    pub fn sauts(&self) -> u32 {
        self.sauts
    }

    fn traiter(&mut self, m: Message) {
        match m {
            Message::Ouvert(i) => self.info = Some(*i),
            Message::Erreur(e) => self.erreur = Some(e),
            Message::Fin { generation } if generation == self.generation => self.fin = true,
            Message::Image { generation, tour, image } if generation == self.generation => {
                self.decodees += 1;
                self.seek_en_cours = false;
                if self.premier_pts.is_none() && generation == 0 {
                    self.premier_pts = image.pts_secondes;
                }
                self.suivante = Some(*image);
                self.suivante_tour = tour;
            }
            // Image ou fin d'une génération périmée (avant un seek) : ignorée.
            Message::Image { .. } | Message::Fin { .. } => {}
        }
    }

    fn chercher(&mut self, position: f64) {
        self.generation += 1;
        self.sauts += 1;
        self.suivante = None;
        self.tour_courant = None;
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
            let duree = self.duree();
            let cible_arriere = self.courante.as_ref().and_then(|f| f.pts_secondes).is_some_and(|p| {
                // Retour au début d'une boucle : le fil a déjà repris au début, on enchaîne.
                let tour = self.boucle_active
                    && duree > 0.0
                    && p >= (duree - 0.5).max(duree * 0.5)
                    && position < SAUT
                    && !self.fin;
                position < p - EPS && self.premier_pts.is_none_or(|premier| p > premier + EPS) && !tour
            });
            let cible_avant = match derniere {
                Some(p) => position > p + SAUT,
                // Démarrage décalé : on saute tout de suite, sans décoder depuis le début.
                None => self.courante.is_none() && self.decodees == 0 && position > DEPART_DECALE,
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
                // Une image du tour suivant d'une boucle attend que la position ait fait le tour
                // (sinon elle serait montrée avant l'heure : ses horodatages repartent de zéro).
                let courante_pts = self.courante.as_ref().and_then(|f| f.pts_secondes);
                let a_son_tour = match (self.tour_courant, courante_pts) {
                    (Some(t), Some(p)) if self.suivante_tour != t => position < p - EPS,
                    _ => true,
                };
                // Une image sans horodatage est montrée dès qu'elle arrive.
                if a_son_tour && s.pts_secondes.is_none_or(|p| p <= position + EPS) {
                    self.courante = self.suivante.take();
                    self.tour_courant = Some(self.suivante_tour);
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
            self.tour_courant = Some(self.suivante_tour);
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
fn travail(
    chemin: PathBuf,
    hw: HwBackend,
    mouvement: bool,
    commandes: Receiver<Commande>,
    messages: SyncSender<Message>,
    arret: Arc<AtomicBool>,
    boucle: Arc<AtomicBool>,
) {
    let opts = DecoderOptions { hw, output: FrameFormat::Nv12, allow_software_fallback: true, natif: true, mouvement };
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
    // Images produites depuis le dernier seek ou début de tour (un fichier vide ne boucle pas).
    let mut images_du_tour = 0u64;
    let mut tour = 0u32;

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
                            images_du_tour = 0;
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
                images_du_tour += 1;
                match decodeur.convert() {
                    Ok(mut image) => {
                        image.pts_secondes = pts;
                        let m = Message::Image { generation, tour, image: Box::new(image) };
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
                                        images_du_tour = 0;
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
            Ok(false) if boucle.load(Ordering::Relaxed) && images_du_tour > 0 => {
                // Fin de fichier en boucle : on reprend au début tout de suite, pendant que la
                // file contient encore la fin du tour précédent.
                match decodeur.seek(0.0) {
                    Ok(()) => {
                        cible = None;
                        dernier_pts = None;
                        images_du_tour = 0;
                        tour += 1;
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
