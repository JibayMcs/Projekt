//! Serveur MCP de Projekt (transport HTTP streamable, local).
//!
//! Le serveur ne touche jamais le graphe : chaque outil envoie une [`Requete`] par un canal,
//! que l'application traite sur son propre thread avec [`Pont::traiter`], en implémentant
//! [`Hote`]. Toute modification passe ainsi par `History` (annulable, en lots atomiques :
//! voir [`appliquer_commandes`]).

mod commandes;
mod outils;
mod serveur;

use std::sync::mpsc;
use std::time::Duration;

use projekt_graph::{Graph, NodeId};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use commandes::{CommandeMcp, ErreurCommande, IdCree, NoeudMcp, PortMcp, ResultatLot, appliquer_commandes};
pub use serveur::{PORT_DEFAUT, ServeurMcp, VARIABLE_PORT, demarrer, port_depuis, port_par_defaut};

/// Taille maximale (côté le plus long, en pixels) d'un snapshot quand l'appelant n'en donne pas.
pub const TAILLE_SNAPSHOT_DEFAUT: u32 = 512;
/// Borne haute de la taille d'un snapshot.
pub const TAILLE_SNAPSHOT_MAX: u32 = 2048;

/// Photo du graphe courant.
#[derive(Debug, Clone)]
pub struct EtatGraphe {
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
    fn annuler(&mut self) -> Result<ResultatHistorique, String>;
    fn refaire(&mut self) -> Result<ResultatHistorique, String>;
    /// Instantané de l'état Ableton, si disponible.
    fn ableton(&mut self) -> Option<Value> {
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
    Annuler,
    Refaire,
    Ableton,
}

/// Réponse de l'application, au même format que la requête.
#[derive(Debug)]
pub enum Reponse {
    Graphe(Box<EtatGraphe>),
    Appliquer(Result<ResultatLot, Vec<ErreurCommande>>),
    Erreurs(RapportErreurs),
    Snapshot(Result<Vec<u8>, String>),
    Historique(Result<ResultatHistorique, String>),
    Ableton(Option<Value>),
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
        Requete::Annuler => Reponse::Historique(hote.annuler()),
        Requete::Refaire => Reponse::Historique(hote.refaire()),
        Requete::Ableton => Reponse::Ableton(hote.ableton()),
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
