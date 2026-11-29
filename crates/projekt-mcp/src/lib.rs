//! Serveur MCP de Projekt (transport HTTP streamable, local).
//!
//! Le serveur ne touche jamais le graphe : chaque outil envoie une [`Requete`] par un canal,
//! que l'application traite sur son propre thread avec [`Pont::traiter`], en implémentant
//! [`Hote`]. Toute modification passe ainsi par `History` (annulable, en lots atomiques :
//! voir [`appliquer_commandes`]).

mod canaux;
mod catalogue;
mod commandes;
mod historique;
mod outils;
mod serveur;

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use projekt_graph::{Graph, NodeId};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use catalogue::{FORMAT_CATALOGUE, catalogue_json, types_de_noeuds};
pub use canaux::{CanalValeur, NoeudCanaux, produit_des_canaux, rapport_canaux};
pub use commandes::{CommandeMcp, ErreurCommande, IdCree, NoeudMcp, PortMcp, ResultatLot, appliquer_commandes, valeur_json};
pub use historique::{REFUS_ANNULER, REFUS_REFAIRE, annuler_depuis_mcp, refaire_depuis_mcp};
pub use serveur::{PORT_DEFAUT, Reveil, ServeurMcp, VARIABLE_PORT, demarrer, demarrer_avec_reveil, port_depuis, port_par_defaut};

/// Taille maximale (côté le plus long, en pixels) d'un snapshot quand l'appelant n'en donne pas.
pub const TAILLE_SNAPSHOT_DEFAUT: u32 = 512;
/// Borne haute de la taille d'un snapshot.
pub const TAILLE_SNAPSHOT_MAX: u32 = 2048;

/// Photo du graphe courant.
#[derive(Debug, Clone)]
pub struct EtatGraphe {
    /// Fichier du projet ouvert (absent : projet jamais enregistré).
    pub chemin: Option<PathBuf>,
    pub graphe: Graph,
    /// Composant ouvert dans l'éditeur (absent : racine du projet).
    pub composant_courant: Option<NodeId>,
    pub peut_annuler: bool,
    pub peut_refaire: bool,
}

/// Erreur portée par un nœud (shader invalide, fichier introuvable...).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErreurNoeud {
    pub noeud: u64,
    pub kind: String,
    pub nom: String,
    pub message: String,
}

/// Erreurs courantes du graphe.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RapportErreurs {
    pub erreurs: Vec<ErreurNoeud>,
    /// Précision éventuelle (rendu indisponible : les erreurs de shader ne sont pas vérifiées).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Résultat d'un `undo` ou d'un `redo`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultatHistorique {
    /// Faux s'il n'y avait rien à annuler (ou à refaire).
    pub effectue: bool,
    pub peut_annuler: bool,
    pub peut_refaire: bool,
    pub revision: u64,
}

/// Demande de réglage des aperçus (outil `set_preview_mode`). Absent : valeur inchangée.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DemandeApercu {
    /// Nom du mode d'aperçu (`tous`, `sortie`, `survol`, `fige`).
    pub mode: Option<String>,
    /// Pause de l'animation du projet (`true`) ou reprise (`false`).
    pub pause: Option<bool>,
}

/// Réglages des aperçus après la demande.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EtatApercu {
    /// Mode courant.
    pub mode: String,
    /// Noms des modes acceptés.
    pub modes: Vec<String>,
    /// Vrai si l'animation du projet est en pause.
    pub pause: bool,
}

/// Instant d'un rendu hors état visible (`snapshot_at`) : un temps du projet en secondes, ou une
/// position du transport Ableton en noires (même conversion que `--snapshot-position`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Moment {
    /// Temps du projet, en secondes.
    Temps(f32),
    /// Position du transport, en noires (le transport simulé est arrêté à cette position).
    Position(f64),
}

/// Demande de rendu à un instant donné (outil `snapshot_at`). Ne modifie pas l'état visible.
#[derive(Debug, Clone, PartialEq)]
pub struct DemandeCadrage {
    /// Nœud à rendre ; absent : la sortie du projet.
    pub noeud: Option<NodeId>,
    pub moment: Moment,
    /// Plus grand côté de l'image (déjà borné par l'outil).
    pub taille_max: u32,
}

/// Action du transport d'un nœud `audio.lecteur` (outil `transport`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionTransport {
    Lecture,
    Pause,
    /// Déplace la lecture à une position, en secondes.
    AllerA,
}

impl ActionTransport {
    /// Nom de la commande côté moteur (`lecture`, `pause`, `aller_a`).
    pub fn commande(self) -> &'static str {
        match self {
            Self::Lecture => "lecture",
            Self::Pause => "pause",
            Self::AllerA => "aller_a",
        }
    }
}

/// Demande de transport envoyée à l'application (outil `transport`).
#[derive(Debug, Clone, PartialEq)]
pub struct DemandeTransport {
    pub noeud: NodeId,
    pub action: ActionTransport,
    /// Position en secondes, pour `AllerA`.
    pub position: Option<f32>,
}

/// L'application, vue du serveur. Toutes les méthodes sont appelées sur le thread qui
/// appelle [`Pont::traiter`].
pub trait Hote {
    /// Graphe courant.
    fn graphe(&mut self) -> EtatGraphe;
    /// Applique un lot de façon atomique (voir [`appliquer_commandes`]).
    fn appliquer(&mut self, commandes: Vec<CommandeMcp>) -> Result<ResultatLot, Vec<ErreurCommande>>;
    /// Évalue le graphe si besoin et rapporte les erreurs par nœud.
    fn erreurs(&mut self) -> RapportErreurs;
    /// Image PNG de la texture d'un nœud, ou de la sortie si `noeud` est absent, dont le plus
    /// grand côté ne dépasse pas `taille_max`.
    fn snapshot(&mut self, noeud: Option<NodeId>, taille_max: u32) -> Result<Vec<u8>, String>;
    /// Annule la dernière modification. Sans `force`, refusé si elle vient de l'utilisateur
    /// (voir [`annuler_depuis_mcp`]).
    fn annuler(&mut self, force: bool) -> Result<ResultatHistorique, String>;
    /// Rétablit la dernière annulation, avec la même règle que [`Hote::annuler`].
    fn refaire(&mut self, force: bool) -> Result<ResultatHistorique, String>;
    /// Canaux courants des nœuds demandés (tous les nœuds Canaux si `None`), tels que la
    /// dernière image rendue les a produits (voir [`rapport_canaux`]).
    fn canaux(&mut self, noeuds: Option<Vec<NodeId>>) -> Result<Vec<NoeudCanaux>, String>;
    /// Enregistre le projet ouvert, dans `chemin` s'il est donné. Renvoie le fichier écrit.
    /// `ecraser` autorise à écraser un fichier existant qui n'est pas le projet ouvert.
    fn enregistrer(&mut self, chemin: Option<PathBuf>, ecraser: bool) -> Result<PathBuf, String>;
    /// Ouvre un projet à la place du projet courant. Renvoie le fichier ouvert.
    fn ouvrir(&mut self, chemin: PathBuf) -> Result<PathBuf, String>;
    /// Instantané de l'état Ableton, si disponible.
    fn ableton(&mut self) -> Option<Value> {
        None
    }
    /// Lit ou règle le mode d'aperçu et la pause (voir [`DemandeApercu`]). Par défaut, indisponible.
    fn apercu(&mut self, _demande: DemandeApercu) -> Result<EtatApercu, String> {
        Err("les modes d'aperçu ne sont pas disponibles dans cette instance".into())
    }
    /// Image PNG d'un nœud (ou de la sortie) rendue à un instant donné, sans toucher à l'état
    /// visible (voir [`DemandeCadrage`]). Par défaut, indisponible.
    fn snapshot_a(&mut self, _demande: DemandeCadrage) -> Result<Vec<u8>, String> {
        Err("le rendu à un instant donné n'est pas disponible dans cette instance".into())
    }
    /// Envoie une commande de transport à un nœud `audio.lecteur` (voir [`DemandeTransport`]).
    /// Renvoie un résumé JSON. Par défaut, indisponible.
    fn transport(&mut self, _demande: DemandeTransport) -> Result<Value, String> {
        Err("le transport n'est pas disponible dans cette instance".into())
    }
    /// Temps GPU mesuré par image et par nœud (outil `get_performance`). Par défaut, indisponible.
    fn performance(&mut self) -> Result<Value, String> {
        Err("la mesure de performance n'est pas disponible dans cette instance".into())
    }
    /// Dossier des projets d'exemple (`list_examples`, `open_example`), s'il existe.
    fn dossier_exemples(&self) -> Option<PathBuf> {
        None
    }
}

/// Requête d'un outil vers l'application.
#[derive(Debug)]
pub enum Requete {
    Graphe,
    Appliquer(Vec<CommandeMcp>),
    Erreurs,
    Snapshot { noeud: Option<NodeId>, taille_max: u32 },
    Annuler { force: bool },
    Refaire { force: bool },
    Canaux { noeuds: Option<Vec<NodeId>> },
    Enregistrer { chemin: Option<PathBuf>, ecraser: bool },
    Ouvrir { chemin: PathBuf },
    Ableton,
    ModeApercu(DemandeApercu),
    CadrageA(DemandeCadrage),
    Transport(DemandeTransport),
    Exemples,
    Performance,
}

/// Réponse de l'application, au même format que la requête.
#[derive(Debug)]
pub enum Reponse {
    Graphe(Box<EtatGraphe>),
    Appliquer(Result<ResultatLot, Vec<ErreurCommande>>),
    Erreurs(RapportErreurs),
    Snapshot(Result<Vec<u8>, String>),
    Historique(Result<ResultatHistorique, String>),
    Canaux(Result<Vec<NoeudCanaux>, String>),
    Chemin(Result<PathBuf, String>),
    Ableton(Option<Value>),
    ModeApercu(Result<EtatApercu, String>),
    CadrageA(Result<Vec<u8>, String>),
    Transport(Result<Value, String>),
    Exemples(Option<PathBuf>),
    Performance(Result<Value, String>),
}

pub(crate) struct Message {
    pub requete: Requete,
    pub reponse: tokio::sync::oneshot::Sender<Reponse>,
}

/// Côté application du canal : à interroger régulièrement (une fois par image, par exemple).
pub struct Pont {
    rx: mpsc::Receiver<Message>,
}

impl Pont {
    /// Traite les requêtes en attente sans bloquer ; renvoie leur nombre.
    pub fn traiter(&self, hote: &mut dyn Hote) -> usize {
        let mut n = 0;
        while let Ok(m) = self.rx.try_recv() {
            repondre(hote, m);
            n += 1;
        }
        n
    }

    /// Attend une requête (au plus `delai`) et la traite : pour un thread dédié (tests).
    /// Renvoie faux si le canal est fermé ou si le délai est écoulé.
    pub fn traiter_une(&self, hote: &mut dyn Hote, delai: Duration) -> bool {
        match self.rx.recv_timeout(delai) {
            Ok(m) => {
                repondre(hote, m);
                true
            }
            Err(_) => false,
        }
    }
}

fn repondre(hote: &mut dyn Hote, m: Message) {
    let r = match m.requete {
        Requete::Graphe => Reponse::Graphe(Box::new(hote.graphe())),
        Requete::Appliquer(c) => Reponse::Appliquer(hote.appliquer(c)),
        Requete::Erreurs => Reponse::Erreurs(hote.erreurs()),
        Requete::Snapshot { noeud, taille_max } => Reponse::Snapshot(hote.snapshot(noeud, taille_max)),
        Requete::Annuler { force } => Reponse::Historique(hote.annuler(force)),
        Requete::Refaire { force } => Reponse::Historique(hote.refaire(force)),
        Requete::Canaux { noeuds } => Reponse::Canaux(hote.canaux(noeuds)),
        Requete::Enregistrer { chemin, ecraser } => Reponse::Chemin(hote.enregistrer(chemin, ecraser)),
        Requete::Ouvrir { chemin } => Reponse::Chemin(hote.ouvrir(chemin)),
        Requete::Ableton => Reponse::Ableton(hote.ableton()),
        Requete::ModeApercu(d) => Reponse::ModeApercu(hote.apercu(d)),
        Requete::CadrageA(d) => Reponse::CadrageA(hote.snapshot_a(d)),
        Requete::Transport(d) => Reponse::Transport(hote.transport(d)),
        Requete::Exemples => Reponse::Exemples(hote.dossier_exemples()),
        Requete::Performance => Reponse::Performance(hote.performance()),
    };
    let _ = m.reponse.send(r);
}

pub(crate) fn canal() -> (mpsc::Sender<Message>, Pont) {
    let (tx, rx) = mpsc::channel();
    (tx, Pont { rx })
}

/// Encode une image en PNG, réduite si son plus grand côté dépasse `taille_max`.
pub fn png_borne(img: &image::RgbaImage, taille_max: u32) -> Result<Vec<u8>, String> {
    let taille_max = taille_max.clamp(1, TAILLE_SNAPSHOT_MAX);
    let (l, h) = img.dimensions();
    let plus_grand = l.max(h);
    let mut sortie = std::io::Cursor::new(Vec::new());
    let ecrire = |i: &image::RgbaImage, s: &mut std::io::Cursor<Vec<u8>>| {
        i.write_to(s, image::ImageFormat::Png).map_err(|e| format!("encodage PNG impossible : {e}"))
    };
    if plus_grand > taille_max {
        let (nl, nh) = ((l * taille_max / plus_grand).max(1), (h * taille_max / plus_grand).max(1));
        let reduite = image::imageops::resize(img, nl, nh, image::imageops::FilterType::Triangle);
        ecrire(&reduite, &mut sortie)?;
    } else {
        ecrire(img, &mut sortie)?;
    }
    Ok(sortie.into_inner())
}
