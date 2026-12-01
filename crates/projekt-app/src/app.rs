//! Interface eframe : éditeur de nœuds, panneau de paramètres, visionneuse, barre d'état,
//! fenêtre de sortie et fichiers.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use eframe::egui_wgpu::RenderState;
use egui::{
    Color32, Key, Modifiers, Pos2, Rect, RichText, ViewportBuilder, ViewportId, emath::TSTransform,
    pos2, vec2,
};
use egui_snarl::ui::SnarlWidget;
use projekt_engine::Engine;
use projekt_graph::rangement;
use projekt_graph::{Ableton, Command, GenreCommentaire, Graph, NodeId, ParamDef, ParamValue, PortType, registry, resolution};
use projekt_link::{Control, LinkHandle, SLOTS};

mod interface;

use interface::{FilMenu, SourceTransport};

use crate::aide;
use crate::apercus::Apercus;
use crate::bibliotheque;
use crate::catalogue::Catalogue;
use crate::code::TamponCode;
use crate::commentaires::{self, EtatCommentaires};
use crate::courbes::HistoriqueCanaux;
use crate::presse_papiers::{self, Presse};
use crate::recherche;
use crate::ecrans::{self, Ecran};
use crate::essai;
use crate::gpu;
use crate::liaison;
use crate::mcp::{self, HoteMcp, Mcp};
use crate::mise_en_page::MiseEnPage;
use crate::modes_apercu::{self, ModeApercu, ReglagesApercu, Situation};
use crate::master::{self, Effet, Pilotage};
use crate::projet::{Configuration, Projet, enregistrer_document, poser_scene};
use crate::sync::{self, Miroir, appliquer};
use crate::theme;
use projekt_audio::DeviceKind;
use crate::toasts::{Niveau, Toasts};
use crate::vue::{self, Recherche, Vue};

const AUTOSAVE: Duration = Duration::from_secs(3);
/// Période de mise à jour des aperçus animés (30 i/s). Les sorties projecteur, et selon le mode
/// la visionneuse, sont calculées à chaque image ; les autres aperçus à cette cadence seulement.
const PERIODE_APERCUS: Duration = Duration::from_millis(33);

pub fn lancer(chemin: Option<PathBuf>, mcp: bool, sans_mise_a_jour: bool) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default().with_title("Projekt").with_inner_size([1400.0, 860.0]),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: {
            let mut wgpu = gpu::configuration_eframe();
            // Présentation de la surface selon la limite de cadence mémorisée (voir `cadence`).
            wgpu.surface = Configuration::standard().limite_cadence().surface();
            wgpu
        },
        ..Default::default()
    };
    let resultat = eframe::run_native(
        "Projekt",
        options,
        Box::new(move |cc| {
            let rs = cc.wgpu_render_state.clone().ok_or("le rendu wgpu n'est pas disponible")?;
            crate::theme::appliquer(&cc.egui_ctx);
            Ok(Box::new(App::new(rs, chemin, mcp, sans_mise_a_jour, cc.egui_ctx.clone())))
        }),
    )
    .map_err(|e| e.to_string());
    // Mise à jour installée : la nouvelle version démarre une fois l'interface détruite, ses
    // ports (MCP, Projekt Link) sont alors libres.
    if let Err(e) = crate::mise_a_jour::relancer_si_demande() {
        eprintln!("mise à jour : {e}");
    }
    resultat
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Onglet {
    Editeur,
    Visionneuse,
}

enum Act {
    Nouveau,
    Ouvrir,
    Enregistrer,
    EnregistrerSous,
    Annuler,
    Retablir,
    /// Ouvre ou ferme la fenêtre d'un nœud de sortie.
    BasculerSortie(NodeId),
    /// Plein écran d'une sortie (sur l'écran de son paramètre `ecran`).
    PleinEcranSortie(NodeId),
    /// Plein écran de toutes les sorties ouvertes (F11), ou de la première.
    PleinEcran,
    OuvrirSorties,
    /// Écran d'une sortie : 0 = celui de la fenêtre, n = n-ième écran détecté.
    ChoisirEcran(NodeId, i32),
    Redetecter,
    Grouper,
    Degrouper,
    /// Range la sélection, ou le niveau affiché si rien n'est sélectionné (Ctrl+R).
    Ranger,
    /// Affiche un composant (`None` : la racine).
    Niveau(Option<NodeId>),
    ExporterComposant(NodeId),
    EnregistrerComposant(NodeId),
    Importer(PathBuf),
    ImporterFichier,
    Resolution([u32; 2]),
    Copier,
    Couper,
    Coller,
    Dupliquer,
    ToutSelectionner,
    Encadrer,
    AjouterCommentaire(GenreCommentaire),
    Cadrer,
    Tout,
    Aide,
    /// Aide, « Rechercher des mises à jour ».
    RechercherMiseAJour,
    /// Pause de l'animation du projet (Espace).
    BasculerPause,
    /// Lecteur audio : lecture, pause, aller à une position (secondes).
    LecteurLecture(NodeId),
    LecteurPause(NodeId),
    LecteurAller(NodeId, f32),
    /// Ajoute un nœud de ce type au centre de l'éditeur (double-clic dans la bibliothèque).
    AjouterNoeud(String),
    /// Ouvre la bibliothèque de nœuds et la recherche (Ctrl+B).
    Bibliotheque,
    /// Affiche l'arborescence du projet (Ctrl+E).
    ArborescenceAffichee,
}

/// Résolutions de projet proposées dans le menu Sortie.
const RESOLUTIONS: [[u32; 2]; 4] = [[1280, 720], [1920, 1080], [2560, 1440], [3840, 2160]];

struct Dialogue {
    ouvrir: bool,
    chemin: String,
    /// Action reprise après un « Enregistrer sous » réussi (lancé depuis la confirmation).
    puis: Option<Remplacement>,
}

/// Action destructrice en attente de la décision de l'utilisateur (projet modifié).
enum Remplacement {
    Nouveau,
    Ouvrir(PathBuf),
}

/// Fenêtre d'un nœud `sortie.ecran` (une par nœud).
#[derive(Default, Clone, Copy)]
struct FenetreSortie {
    ouverte: bool,
    plein_ecran: bool,
}

/// Chemin demandé pour exporter un composant (`Some`) ou importer un fichier (`None`).
struct DialogueComposant {
    exporter: Option<NodeId>,
    chemin: String,
}

pub struct App {
    rs: RenderState,
    config: Configuration,
    /// Document édité : le projet ouvert, ou le fichier de la scène chargée par le Master.
    projet: Projet,
    /// Projet principal (chemin, table des scènes, noms de slots, autosave) mis de côté pendant
    /// qu'une scène est chargée ; `None` tant qu'aucune scène n'a été chargée.
    principal: Option<Projet>,
    miroir: Miroir,
    moteur: Engine,
    apercus: Apercus,
    onglet: Onglet,
    selection: Vec<NodeId>,
    /// Sélection posée par l'application (Ctrl+A, collage) : l'éditeur ne sait pas la faire.
    selection_manuelle: Vec<NodeId>,
    selection_editeur: Vec<NodeId>,
    cible_vue: Option<TSTransform>,
    animation_vue: vue::AnimationVue,
    /// Aperçus des nœuds hors sortie : instant, révision du graphe, nœuds et largeur de
    /// miniature de la dernière mise à jour (ils ne sont recalculés qu'à cadence limitée).
    apercus_maj: Instant,
    apercus_revision: u64,
    apercus_noeuds: Vec<NodeId>,
    apercus_largeur: u32,
    /// `PROJEKT_APERCUS=tout` : ancien comportement (tout évalué à chaque image, textures pleine
    /// résolution), pour comparer les mesures de `PROJEKT_PROFIL=1`.
    apercus_tout: bool,
    courbes: HistoriqueCanaux,
    commentaires: EtatCommentaires,
    aide: bool,
    tampon_code: TamponCode,
    /// Notifications discrètes (erreurs, confirmations).
    toasts: Toasts,
    /// Mise en page de l'interface (largeur des panneaux, onglet de gauche), mémorisée.
    mep: MiseEnPage,
    mep_memorisee: MiseEnPage,
    catalogue: Catalogue,
    /// Source de transport choisie dans la barre d'outils (`None` : automatique).
    source_transport: Option<SourceTransport>,
    /// Position en cours de glissement sur la barre du lecteur audio (nœud, secondes).
    seek: Option<(NodeId, f32)>,
    menu_fil: Option<FilMenu>,
    /// Exemples proposés par l'état vide.
    exemples: Vec<(String, PathBuf)>,
    /// Dernière position du curseur dans l'éditeur (les dépôts de fichiers n'en portent pas).
    dernier_curseur: Option<Pos2>,
    geste: u64,
    fps: f32,
    temps_rendu_ms: f32,
    /// Limite de cadence choisie (barre d'outils, mémorisée).
    limite_cadence: crate::cadence::Limite,
    /// Limite appliquée à la surface wgpu (pour ne la reconfigurer qu'au changement).
    limite_surface: crate::cadence::Limite,
    /// Instant de la dernière évaluation du graphe (borne de cadence, voir `ui`).
    derniere_evaluation: Instant,
    dialogue: Option<Dialogue>,
    confirmation: Option<Remplacement>,
    /// Mises à jour : vérification, bandeau, installation.
    maj: crate::mise_a_jour::Controleur,
    /// Question « enregistrer avant d'installer ? » en attente.
    maj_confirmation: bool,
    recherche_menu: Recherche,
    recherche_tab: Option<(Pos2, Recherche)>,
    transform: TSTransform,
    rect_editeur: Rect,
    sorties: BTreeMap<NodeId, FenetreSortie>,
    ecrans: Vec<Ecran>,
    dialogue_composant: Option<DialogueComposant>,
    /// Nom en cours de saisie dans le panneau (nœud, texte), appliqué à la perte du focus.
    renommage: Option<(NodeId, String)>,
    /// Tout cadrer dès que l'éditeur est affiché (au lancement, après un changement de niveau).
    cadrer_tout: bool,
    /// Cadrage automatique en cours : zone d'éditeur utilisée et images restantes. Tant que la
    /// mise en page de la fenêtre se stabilise (panneaux posés après la première image), un
    /// changement de zone relance le cadrage ; une action de l'utilisateur l'arrête.
    cadrage_auto: Option<(egui::Rect, u32)>,
    derniere_sauvegarde: Instant,
    adaptateur: String,
    /// Réception Projekt Link (`None` si le port n'a pas pu être ouvert, voir `liaison_erreur`).
    liaison: Option<LinkHandle>,
    liaison_erreur: Option<String>,
    /// Serveur MCP intégré (`None` si désactivé ou si son port est occupé, voir le message).
    mcp: Option<Mcp>,
    /// Ports (« MCP », « Projekt Link ») tenus par une autre instance de Projekt : la barre d'état
    /// le signale tant que l'instance tourne.
    ports_occupes: Vec<&'static str>,
    /// Commandes du Master et état de séance (fondu au noir, scène chargée, message).
    pilotage: Pilotage,
    /// Scène en cours de lecture en tâche de fond : (numéro, fichier, résultat attendu).
    chargement_scene: Option<(u8, PathBuf, Receiver<Result<Graph, String>>)>,
    /// Fenêtre « Ableton » (slots et scènes) ouverte.
    fenetre_ableton: bool,
    /// Fenêtre « Performance » (coût GPU par nœud) ouverte.
    fenetre_performance: bool,
    /// Badge de coût GPU sur chaque nœud (menu Vue).
    afficher_couts: bool,
    /// Réglages Ableton en cours d'édition dans la fenêtre, appliqués par « Appliquer ».
    edition_ableton: Option<Ableton>,
    /// Périphériques d'entrée audio proposés par le panneau de l'analyse audio, et leur mise à jour.
    /// Périphériques proposés par `audio.analyse`, avec leur catégorie (son joué ou entrée).
    peripheriques_audio: Vec<(String, projekt_audio::DeviceKind)>,
    /// Depuis quand chaque nœud `audio.analyse` capte un périphérique ouvert sans son.
    silences: crate::diagnostic_audio::Silences,
    peripheriques_maj: Option<Instant>,
    /// Aides d'essai (`PROJEKT_ESSAI=1`) : positions des en-têtes écrites pour le banc visuel.
    essai: Option<essai::Positions>,
    /// Mesure du coût par image (`PROJEKT_PROFIL=1`) : évaluation, aperçus, éditeur, image.
    profil: Option<essai::Profil>,
    /// Durée de l'éditeur de nœuds de l'image (ms), pour le profil.
    ms_editeur: f64,
    /// Mode d'aperçu, et temps du projet (gelé pendant la pause).
    reglages: ReglagesApercu,
    /// Aperçus épinglés en temps réel (animés dans tous les modes sauf « Tous », qui anime déjà tout).
    epingles: BTreeSet<NodeId>,
    /// Nœud survolé dans l'éditeur à la dernière image (aperçu au survol).
    survol: Option<NodeId>,
    /// Aperçus animés de la dernière mise à jour (une nouvelle liste relance la mise à jour).
    apercus_animes: BTreeSet<NodeId>,
    /// Recherche de l'arborescence (panneau de gauche).
    recherche_arbre: String,
    /// Nœud épinglé : le panneau de paramètres le garde, quelle que soit la sélection.
    fixe: Option<NodeId>,
    /// Nœud à sélectionner et cadrer dès que le niveau demandé est affiché.
    focus_apres: Option<NodeId>,
    /// Transition de zoom à jouer au prochain cadrage : `true` en entrant dans un composant,
    /// `false` en en sortant.
    transition: Option<bool>,
    /// Plus grand identifiant de nœud vu : un nœud plus grand est un nouveau nœud (il prend le focus).
    max_id_connu: u64,
    /// Boîte de dialogue « Parcourir… » en cours : résultat attendu (nœud, paramètre, fichier choisi).
    parcourir: Option<Receiver<(NodeId, String, Option<PathBuf>)>>,
    /// Aides d'essai : lignes de l'arborescence et bouton « Remonter » de la dernière image.
    lignes_arbre: Vec<(NodeId, String, Rect)>,
    rect_remonter: Option<Rect>,
    /// Liste « Son à analyser » du panneau, relevée pour l'aide d'essai (`None` hors essai).
    rect_source_audio: Option<Rect>,
}

impl App {
    fn new(rs: RenderState, chemin: Option<PathBuf>, mcp_actif: bool, sans_mise_a_jour: bool, ctx: egui::Context) -> Self {
        let config = Configuration::standard();
        let limite_cadence = config.limite_cadence();
        // Vérification des mises à jour : fil d'arrière-plan, jamais bloquante (voir `mise_a_jour`).
        let mut maj = crate::mise_a_jour::Controleur::standard(config.dossier().to_path_buf());
        maj.au_demarrage(sans_mise_a_jour);
        let mut avertissements = vec![];
        let projet = match chemin.map(|c| Projet::ouvrir_ou_creer(&c)) {
            Some(Ok(p)) => p,
            ouverture => {
                if let Some(Err(e)) = ouverture {
                    avertissements.push(e);
                }
                let (p, avertissement) = config.charger_session();
                avertissements.extend(avertissement);
                p
            }
        };
        // Ports tenus par une autre instance de Projekt : affichés en permanence dans la barre d'état.
        let mut ports_occupes: Vec<&'static str> = vec![];
        let (liaison, liaison_erreur) = match LinkHandle::start() {
            Ok(l) => (Some(l), None),
            Err(e) => {
                let texte = master::message_erreur_liaison(projekt_link::port_from_env(), &e);
                if e.kind() == std::io::ErrorKind::AddrInUse {
                    ports_occupes.push("Link");
                    println!("{texte}");
                }
                avertissements.push(texte.clone());
                (None, Some(texte))
            }
        };
        // Le réveil passe par le contexte d'interface : une requête MCP relance la boucle même si
        // la fenêtre est réduite ou cachée (voir `logic`).
        let mcp = if mcp_actif {
            match mcp::lancer_avec_reveil(projekt_mcp::port_par_defaut(), std::sync::Arc::new(move || ctx.request_repaint())) {
                Ok(m) => Some(m),
                Err(e) => {
                    if e.starts_with(mcp::PREFIXE_AUTRE_INSTANCE) {
                        ports_occupes.push("MCP");
                    }
                    avertissements.push(e);
                    None
                }
            }
        } else {
            None
        };
        let mut toasts = Toasts::default();
        for a in &avertissements {
            toasts.pousser(Niveau::deviner(a), a.clone(), Instant::now());
        }
        let mep = config.mise_en_page();
        let moteur = Engine::new(rs.device.clone(), rs.queue.clone());
        let info = rs.adapter.get_info();
        // Mode : variable `PROJEKT_APERCU` (session seulement), sinon la configuration, sinon « Au survol ».
        let mode = std::env::var("PROJEKT_APERCU")
            .ok()
            .and_then(|v| ModeApercu::depuis_nom(&v))
            .or_else(|| config.mode_apercu().and_then(|v| ModeApercu::depuis_nom(&v)))
            .unwrap_or_default();
        Self {
            adaptateur: format!("{} ({:?})", info.name, info.backend),
            rs,
            config,
            projet,
            principal: None,
            miroir: Miroir::nouveau(),
            moteur,
            apercus: Apercus::default(),
            onglet: Onglet::Editeur,
            selection: vec![],
            selection_manuelle: vec![],
            selection_editeur: vec![],
            cible_vue: None,
            animation_vue: vue::AnimationVue::default(),
            apercus_maj: Instant::now(),
            apercus_revision: u64::MAX,
            apercus_noeuds: Vec::new(),
            apercus_largeur: 0,
            apercus_tout: std::env::var("PROJEKT_APERCUS").is_ok_and(|v| v == "tout"),
            epingles: BTreeSet::new(),
            recherche_arbre: String::new(),
            fixe: None,
            focus_apres: None,
            transition: None,
            max_id_connu: u64::MAX,
            parcourir: None,
            lignes_arbre: Vec::new(),
            rect_remonter: None,
            rect_source_audio: None,
            survol: None,
            apercus_animes: BTreeSet::new(),
            courbes: HistoriqueCanaux::default(),
            commentaires: EtatCommentaires::default(),
            aide: false,
            tampon_code: TamponCode::default(),
            toasts,
            mep,
            mep_memorisee: mep,
            catalogue: Catalogue::default(),
            source_transport: None,
            seek: None,
            menu_fil: None,
            exemples: aide::exemples(8),
            dernier_curseur: None,
            geste: 0,
            reglages: ReglagesApercu { mode, horloge: modes_apercu::Horloge::nouvelle(Instant::now()) },
            fps: 60.0,
            temps_rendu_ms: 0.0,
            limite_cadence,
            limite_surface: limite_cadence,
            derniere_evaluation: Instant::now(),
            dialogue: None,
            confirmation: None,
            maj,
            maj_confirmation: false,
            recherche_menu: Recherche::default(),
            recherche_tab: None,
            transform: TSTransform::IDENTITY,
            rect_editeur: Rect::NOTHING,
            sorties: BTreeMap::new(),
            ecrans: ecrans::detecter(),
            dialogue_composant: None,
            renommage: None,
            cadrer_tout: true,
            cadrage_auto: None,
            derniere_sauvegarde: Instant::now(),
            liaison,
            liaison_erreur,
            mcp,
            ports_occupes,
            pilotage: Pilotage::default(),
            chargement_scene: None,
            fenetre_ableton: false,
            fenetre_performance: false,
            afficher_couts: true,
            edition_ableton: None,
            peripheriques_audio: Vec::new(),
            silences: crate::diagnostic_audio::Silences::default(),
            peripheriques_maj: None,
            essai: essai::Positions::depuis_env(),
            profil: essai::Profil::depuis_env(),
            ms_editeur: 0.0,
        }
    }

    /// Projet principal : celui de l'utilisateur, même quand une scène est chargée.
    fn principal(&self) -> &Projet {
        self.principal.as_ref().unwrap_or(&self.projet)
    }

    fn principal_mut(&mut self) -> &mut Projet {
        match self.principal.as_mut() {
            Some(p) => p,
            None => &mut self.projet,
        }
    }

    /// Vrai si le projet principal ou le document ouvert a des changements non enregistrés.
    fn modifie_ouvert(&self) -> bool {
        self.projet.modifie() || self.principal.as_ref().is_some_and(Projet::modifie)
    }

    /// Enregistrement automatique du projet principal (la scène chargée s'enregistre dans son
    /// fichier, avec Ctrl+S).
    fn sauvegarder_auto(&mut self) -> Result<(), String> {
        let config = &self.config;
        match self.principal.as_mut() {
            Some(p) => p.sauvegarde_auto(config),
            None => self.projet.sauvegarde_auto(config),
        }
    }

    fn signaler(&mut self, texte: impl Into<String>) {
        let texte = texte.into();
        let niveau = Niveau::deviner(&texte);
        self.notifier(niveau, texte);
    }

    /// Nœuds évalués à chaque image : sorties projecteur et nœuds sans sortie Texture.
    /// Le nœud produit-il une texture (donc un aperçu) ? Les nœuds valeur et canaux n'en ont pas.
    fn produit_texture(&self, n: NodeId) -> bool {
        self.projet
            .history
            .graph()
            .node(n)
            .is_some_and(|x| registry().get(&x.kind).is_some_and(|k| k.sorties.iter().any(|p| p.type_ == PortType::Texture)))
    }

    /// Aperçu qui attend son premier calcul : nœud à texture, sans texture ni erreur.
    fn attend_image(&self, n: NodeId) -> bool {
        self.produit_texture(n) && self.moteur.texture(n).is_none() && self.moteur.erreur(n).is_none()
    }

    /// Mode d'aperçu choisi par l'utilisateur (barre d'outils, MCP) : mémorisé dans la configuration.
    fn definir_mode(&mut self, mode: ModeApercu) {
        if mode != self.reglages.mode {
            self.reglages.mode = mode;
            self.enregistrer_mode();
        }
    }

    fn enregistrer_mode(&mut self) {
        if let Err(e) = self.config.memoriser_mode_apercu(self.reglages.mode.nom()) {
            self.signaler(e);
        }
    }

    /// Pause de l'animation du projet (Espace) : le temps du projet est gelé, la sortie reste affichée.
    fn basculer_pause(&mut self) {
        self.reglages.horloge.basculer(Instant::now());
    }

    /// Nœud de l'éditeur sous le pointeur, pour l'aperçu au survol (géométrie du nœud, coordonnées du graphe).
    fn noeud_survole(&self, ctx: &egui::Context) -> Option<NodeId> {
        if self.onglet != Onglet::Editeur {
            return None;
        }
        let p = ctx.pointer_latest_pos().filter(|p| self.rect_editeur.contains(*p))?;
        let q = self.transform.inverse() * p;
        let taille = vec2(sync::TAILLE_NOEUD[0], sync::TAILLE_NOEUD[1]);
        self.projet
            .history
            .graph()
            .enfants(self.niveau())
            .filter(|n| Rect::from_min_size(pos2(n.position[0], n.position[1]), taille).contains(q))
            .map(|n| n.id)
            .last()
    }

    /// Nœuds dont un aperçu est visible : ceux de l'éditeur dans la zone affichée, la sélection
    /// (panneau, visionneuse) et la source de l'aperçu des composants affichés.
    fn noeuds_a_apercevoir(&self) -> Vec<NodeId> {
        let zone = self.rect_editeur;
        let vue = (zone.is_positive() && zone.is_finite()).then(|| (self.transform.inverse() * zone).expand(sync::TAILLE_NOEUD[0]));
        choisir_apercus(self.projet.history.graph(), self.niveau(), &self.selection, self.onglet == Onglet::Editeur, vue)
    }

    /// Tous les nœuds de sortie du projet (composants compris), par identifiant.
    fn noeuds_sortie(&self) -> Vec<NodeId> {
        self.projet.history.graph().nodes().filter(|n| n.kind == "sortie.ecran").map(|n| n.id).collect()
    }

    /// Composant affiché dans l'éditeur (`None` : racine).
    fn niveau(&self) -> Option<NodeId> {
        self.miroir.niveau()
    }

    /// Écran choisi pour une sortie (paramètre `ecran`) : `None` pour celui de la fenêtre.
    fn ecran_de(&self, n: NodeId) -> Option<usize> {
        match self.projet.history.graph().node(n).and_then(|x| x.params.get("ecran")) {
            Some(ParamValue::Int(i)) if *i > 0 && (*i as usize) <= self.ecrans.len() => Some(*i as usize - 1),
            _ => None,
        }
    }

    /// Affiche le composant `niveau` (`None` : la racine) et le cadre.
    fn aller_au_niveau(&mut self, niveau: Option<NodeId>) {
        let niveau = niveau.filter(|c| self.projet.history.graph().est_composant(*c));
        if niveau == self.niveau() {
            return;
        }
        self.envoyer_code(true);
        // Zoom avant en descendant dans un composant, arrière en remontant.
        let g = self.projet.history.graph();
        let entrant = match (self.niveau(), niveau) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some(ancien), Some(nouveau)) => g.ancetres(Some(nouveau)).contains(&ancien),
        };
        self.transition = Some(entrant);
        self.miroir.set_niveau(niveau);
        self.selection.clear();
        self.selection_manuelle.clear();
        self.selection_editeur.clear();
        self.renommage = None;
        self.cadrer_tout = true;
    }

    /// Sort du composant ouvert (bouton « Remonter », Retour arrière, Échap) : le composant quitté
    /// reste sélectionné.
    fn remonter(&mut self) {
        let Some((parent, c)) = cible_remonter(self.projet.history.graph(), self.niveau()) else { return };
        self.aller_au_niveau(parent);
        self.selection_manuelle = vec![c];
        self.selection = vec![c];
    }

    /// Va au nœud `n` (ouvre son niveau si besoin), le sélectionne et le cadre.
    fn aller_au_noeud(&mut self, n: NodeId) {
        let Some((parent, change)) = cible_aller_au_noeud(self.projet.history.graph(), self.niveau(), n) else { return };
        self.aller_au_niveau(parent);
        self.selection_manuelle = vec![n];
        self.selection = vec![n];
        if change {
            self.focus_apres = Some(n);
        } else {
            self.cadrer(true);
        }
    }

    /// Cherche un nœud nouvellement créé (identifiant plus grand que tous ceux déjà vus) : il
    /// prend le focus du panneau de paramètres.
    fn focus_nouveau_noeud(&mut self) {
        let g = self.projet.history.graph();
        let max = g.nodes().map(|n| n.id.0).max().unwrap_or(0);
        let ancien = self.max_id_connu;
        self.max_id_connu = max;
        if ancien == u64::MAX || max <= ancien {
            return;
        }
        let niveau = self.niveau();
        if let Some(n) = g.nodes().filter(|n| n.id.0 > ancien && n.parent == niveau).map(|n| n.id).max() {
            self.selection_manuelle = vec![n];
        }
    }

    fn grouper(&mut self) {
        let ids = self.noeuds_selectionnes();
        if ids.is_empty() {
            self.signaler("Sélectionnez des nœuds à grouper");
            return;
        }
        match appliquer(&mut self.projet.history, Command::Group { nodes: ids, nom: None }, None) {
            Ok(c) => {
                self.selection_manuelle = c.into_iter().collect();
                self.selection = self.selection_manuelle.clone();
            }
            Err(e) => self.signaler(e),
        }
    }

    /// Range les nœuds de la sélection (ou tout le niveau affiché) de gauche à droite selon le
    /// flux. Un seul lot de déplacements : un seul pas d'annulation.
    fn ranger(&mut self) {
        let niveau = self.niveau();
        let selection = self.noeuds_selectionnes();
        let cmd = if selection.is_empty() {
            rangement::ranger(self.projet.history.graph(), niveau, None)
        } else {
            rangement::ranger(self.projet.history.graph(), niveau, Some(&selection))
        };
        if let Err(e) = appliquer(&mut self.projet.history, cmd, None) {
            self.signaler(e);
        }
    }

    /// Dégroupe les composants sélectionnés (un seul pas d'annulation).
    fn degrouper(&mut self) {
        let g = self.projet.history.graph();
        let composants: Vec<NodeId> = self.noeuds_selectionnes().into_iter().filter(|n| g.est_composant(*n)).collect();
        if composants.is_empty() {
            self.signaler("Sélectionnez un composant à dégrouper");
            return;
        }
        let cmd = Command::Batch(composants.iter().map(|c| Command::Ungroup { composant: *c }).collect());
        match appliquer(&mut self.projet.history, cmd, None) {
            Ok(_) => {
                self.selection.clear();
                self.selection_manuelle.clear();
            }
            Err(e) => self.signaler(e),
        }
    }

    /// Importe un fichier de composant au centre de l'éditeur, dans le composant affiché.
    fn importer(&mut self, chemin: &std::path::Path) {
        let fichier = match bibliotheque::lire(chemin) {
            Ok(f) => f,
            Err(e) => return self.signaler(e),
        };
        let c = self.transform.inverse() * self.rect_editeur.center();
        let pos = if c.x.is_finite() && c.y.is_finite() { [c.x, c.y] } else { [0.0, 0.0] };
        let r = fichier
            .commande_importer(self.projet.history.graph(), pos, self.niveau())
            .map_err(|e| e.to_string())
            .and_then(|(cmd, id)| appliquer(&mut self.projet.history, cmd, None).map(|_| id));
        match r {
            Ok(id) => {
                self.selection_manuelle = vec![id];
                self.selection = vec![id];
                self.signaler(format!("Composant importé : {}", fichier.nom()));
            }
            Err(e) => self.signaler(e),
        }
    }

    /// Change de projet : le projet principal et la scène chargée sont remplacés.
    fn remplacer_projet(&mut self, projet: Projet) {
        self.principal = None;
        self.projet = projet;
        self.reinitialiser_document();
        let _ = self.sauvegarder_auto();
    }

    /// Nouveau moteur (états propres) et éditeur reconstruit pour le document courant.
    fn reinitialiser_document(&mut self) {
        self.moteur = Engine::new(self.rs.device.clone(), self.rs.queue.clone());
        self.apercus.vider(&self.rs);
        self.miroir.reinitialiser();
        self.tampon_code = TamponCode::default();
        self.selection.clear();
        self.selection_manuelle.clear();
        self.selection_editeur.clear();
        self.fixe = None;
        self.focus_apres = None;
        self.max_id_connu = u64::MAX;
        self.courbes = HistoriqueCanaux::default();
        self.commentaires = EtatCommentaires::default();
    }

    /// Exécute le remplacement du projet.
    fn remplacer(&mut self, r: Remplacement) {
        match r {
            Remplacement::Nouveau => self.remplacer_projet(Projet::vide()),
            Remplacement::Ouvrir(chemin) => match Projet::ouvrir(&chemin) {
                Ok(p) => {
                    self.remplacer_projet(p);
                    self.signaler(format!("Ouvert : {}", chemin.display()));
                }
                Err(e) => self.signaler(e),
            },
        }
    }

    /// Envoie le code en attente, puis remplace le projet, ou demande confirmation s'il a des
    /// modifications non enregistrées (l'enregistrement automatique n'est alors pas touché).
    fn demander_remplacement(&mut self, r: Remplacement) {
        self.envoyer_code(true);
        if self.modifie_ouvert() {
            self.confirmation = Some(r);
        } else {
            self.remplacer(r);
        }
    }

    /// Reçoit les commandes du Master, les exécute, annonce l'état et fournit l'instantané
    /// Ableton du moteur (à chaque image).
    fn synchroniser_ableton(&mut self) {
        let controles = self.liaison.as_ref().map(LinkHandle::drain_controls).unwrap_or_default();
        let effets: Vec<Effet> = {
            // Table des scènes et dossier : ceux du projet principal, même pendant une scène.
            let modifie = self.modifie_ouvert();
            let principal = self.principal.as_ref().unwrap_or(&self.projet);
            let dossier = principal.chemin.as_deref().and_then(Path::parent);
            let table = principal.history.graph().ableton();
            controles.into_iter().filter_map(|c| self.pilotage.traiter(c, table, dossier, modifie)).collect()
        };
        for e in effets {
            self.executer_effet(e);
        }
        match &self.liaison {
            Some(l) => {
                self.moteur.set_ableton(Some(l.snapshot()));
                l.set_status(self.pilotage.statut());
            }
            // Sans liaison, l'état reste « absent » : on ne le signale qu'à la première image où il
            // disparaît. Sinon chaque image marquerait l'état modifié et tous les nœuds temporels
            // seraient recalculés, même en pause.
            None if self.moteur.ableton().is_some() => self.moteur.set_ableton(None),
            None => {}
        }
    }

    /// Exécute un effet d'une commande du Master ou de la fenêtre Ableton.
    fn executer_effet(&mut self, e: Effet) {
        match e {
            Effet::PleinEcran(on) => {
                let noeuds = self.noeuds_sortie();
                if noeuds.is_empty() {
                    self.pilotage.signaler("plein écran : le projet n'a pas de sortie");
                    return;
                }
                for n in noeuds {
                    let f = if on { FenetreSortie { ouverte: true, plein_ecran: true } } else { FenetreSortie::default() };
                    self.sorties.insert(n, f);
                }
            }
            Effet::Scene { numero, chemin } => {
                // La lecture se fait en tâche de fond : le rendu continue pendant ce temps.
                let rx = master::lire_scene(chemin.clone());
                self.chargement_scene = Some((numero, chemin, rx));
            }
        }
    }

    /// Traite les requêtes du serveur MCP en attente, sur ce thread, avant l'évaluation de
    /// l'image : elles passent par `History` comme un geste de l'utilisateur. Le code tapé mais
    /// pas encore envoyé (délai de frappe) est envoyé d'abord, sans forcer l'envoi à chaque image.
    /// `temps` : instant de l'image en cours, le même que celui de l'évaluation de l'image.
    fn traiter_mcp(&mut self, temps: f32) -> usize {
        if self.mcp.is_none() {
            return 0;
        }
        self.envoyer_code(false);
        let Some(mcp) = self.mcp.as_ref() else { return 0 };
        let mode_avant = self.reglages.mode;
        let remplace = {
            let mut hote = HoteMcp {
                projet: &mut self.projet,
                principal: &mut self.principal,
                moteur: Some(&mut self.moteur),
                composant: self.miroir.niveau(),
                temps,
                projet_remplace: false,
                reglages: Some(&mut self.reglages),
            };
            let n = mcp.pont.traiter(&mut hote);
            (hote.projet_remplace, n)
        };
        if self.reglages.mode != mode_avant {
            self.enregistrer_mode();
        }
        // Un projet ouvert par un agent remplace le document : même remise à zéro que « Ouvrir ».
        if remplace.0 {
            self.reinitialiser_document();
            let _ = self.sauvegarder_auto();
        }
        remplace.1
    }

    /// Applique la scène lue en tâche de fond, dès qu'elle est prête.
    fn recevoir_scene(&mut self) {
        let Some((numero, chemin, rx)) = self.chargement_scene.take() else { return };
        match rx.try_recv() {
            Ok(Ok(graphe)) => self.appliquer_scene(numero, chemin, graphe),
            Ok(Err(e)) => self.pilotage.signaler(format!("scène {numero} : {e}")),
            Err(TryRecvError::Empty) => self.chargement_scene = Some((numero, chemin, rx)),
            Err(TryRecvError::Disconnected) => self.pilotage.signaler(format!("scène {numero} : chargement interrompu")),
        }
    }

    /// La scène remplace le graphe affiché ; le projet principal est mis de côté (voir
    /// [`poser_scene`]) et garde sa table des scènes, ses noms de slots et son autosave.
    fn appliquer_scene(&mut self, numero: u8, chemin: PathBuf, graphe: Graph) {
        self.max_id_connu = u64::MAX;
        self.fixe = None;
        // Un projet modifié pendant la lecture n'est pas remplacé.
        if self.modifie_ouvert() {
            self.pilotage.signaler(format!("scène {numero} refusée : projet modifié, enregistrer d'abord"));
            return;
        }
        let nom = chemin.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        self.envoyer_code(true);
        poser_scene(&mut self.projet, &mut self.principal, graphe, chemin);
        self.reinitialiser_document();
        let _ = self.sauvegarder_auto();
        self.pilotage.charge(numero, &nom);
        self.cadrer_tout = true;
    }

    /// Indicateur Ableton de la barre d'état ; un clic ouvre la fenêtre des slots et des scènes.
    fn indicateur_ableton(&mut self, ui: &mut egui::Ui) {
        let gris = Color32::GRAY;
        let (texte, couleur, survol) = match (&self.liaison, self.moteur.ableton()) {
            (None, _) => (
                "Ableton : réception indisponible".to_string(),
                Color32::from_rgb(230, 120, 120),
                self.liaison_erreur.clone().unwrap_or_default(),
            ),
            (Some(_), Some(snap)) => {
                let r = master::resume(snap, self.principal().history.graph().ableton());
                let couleur = if r.connecte { Color32::from_rgb(140, 220, 140) } else { gris };
                (master::texte_resume(&r), couleur, "Cliquer : noms des slots et scènes du projet".to_string())
            }
            (Some(_), None) => ("Ableton : en attente de Projekt Link".to_string(), gris, String::new()),
        };
        let reponse = ui.selectable_label(self.fenetre_ableton, egui::RichText::new(texte).color(couleur));
        let reponse = if survol.is_empty() { reponse } else { reponse.on_hover_text(survol) };
        if reponse.clicked() {
            self.fenetre_ableton = !self.fenetre_ableton;
        }
    }

    /// Fenêtre « Performance » : temps GPU par image, cadence de la sortie, nœuds par coût.
    fn afficher_fenetre_performance(&mut self, ctx: &egui::Context) {
        if !self.fenetre_performance {
            return;
        }
        let mut ouverte = true;
        let mut cible = None;
        egui::Window::new("Performance").open(&mut ouverte).default_width(380.0).default_height(360.0).resizable(true).show(ctx, |ui| {
            cible = crate::performance::panneau(ui, self.projet.history.graph(), &self.moteur, self.fps);
        });
        self.fenetre_performance = ouverte;
        if let Some(n) = cible {
            self.selection = std::iter::once(n).collect();
        }
    }

    /// Fenêtre « Ableton » : noms des slots et table des scènes, enregistrés dans le projet.
    fn afficher_fenetre_ableton(&mut self, ctx: &egui::Context) {
        if !self.fenetre_ableton {
            return;
        }
        let mut edition = self.edition_ableton.take().unwrap_or_else(|| self.principal().history.graph().ableton().clone());
        edition.scenes.resize(Ableton::SCENES_MAX, String::new());
        let mut ouverte = true;
        let (mut valider, mut reinitialiser, mut charger) = (false, false, None);
        egui::Window::new("Ableton").open(&mut ouverte).default_width(440.0).resizable(true).show(ctx, |ui| {
            ui.strong("Noms des slots");
            egui::Grid::new("noms_slots").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                for s in 1..=SLOTS as u8 {
                    ui.label(format!("Slot {s}"));
                    let mut nom = edition.noms_slots.get(&s).cloned().unwrap_or_default();
                    if ui.add(egui::TextEdit::singleline(&mut nom).desired_width(280.0)).changed() {
                        if nom.trim().is_empty() {
                            edition.noms_slots.remove(&s);
                        } else {
                            edition.noms_slots.insert(s, nom);
                        }
                    }
                    ui.end_row();
                }
            });
            ui.separator();
            ui.strong("Scènes (fichiers .projekt, relatifs au dossier du projet)");
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                egui::Grid::new("scenes").num_columns(3).spacing([12.0, 4.0]).show(ui, |ui| {
                    for (i, chemin) in edition.scenes.iter_mut().enumerate() {
                        let n = i as i32 + 1;
                        ui.label(format!("Scène {n}"));
                        let chargeable = !chemin.trim().is_empty();
                        ui.add(egui::TextEdit::singleline(chemin).desired_width(280.0).hint_text("aucune"));
                        if ui.add_enabled(chargeable, egui::Button::new("Charger")).clicked() {
                            charger = Some(n);
                        }
                        ui.end_row();
                    }
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                valider |= ui.button("Appliquer").clicked();
                reinitialiser |= ui.button("Réinitialiser").clicked();
                ui.weak("Annulable (Ctrl+Z)");
            });
        });
        if reinitialiser {
            edition = self.principal().history.graph().ableton().clone();
        }
        if valider {
            let mut reglages: Ableton = edition.clone();
            while reglages.scenes.last().is_some_and(|s| s.trim().is_empty()) {
                reglages.scenes.pop();
            }
            match appliquer(&mut self.principal_mut().history, Command::SetAbleton { ableton: reglages }, None) {
                Ok(_) => self.signaler("Réglages Ableton enregistrés dans le projet"),
                Err(e) => self.signaler(e),
            }
            edition = self.principal().history.graph().ableton().clone();
        }
        self.edition_ableton = Some(edition);
        if !ouverte {
            self.fenetre_ableton = false;
            self.edition_ableton = None;
        }
        if let Some(n) = charger {
            // Même chemin que la commande du Master (scène refusée si le projet est modifié).
            let modifie = self.modifie_ouvert();
            let dossier = self.principal().chemin.as_deref().and_then(Path::parent).map(Path::to_path_buf);
            let table = self.principal().history.graph().ableton().clone();
            if let Some(e) = self.pilotage.traiter(Control::Scene(n), &table, dossier.as_deref(), modifie) {
                self.executer_effet(e);
            }
        }
    }

    fn fenetre_confirmation(&mut self, ctx: &egui::Context) {
        if self.confirmation.is_none() {
            return;
        }
        let (mut enregistrer, mut perdre, mut annuler) = (false, false, false);
        egui::Window::new("Modifications non enregistrées")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label("Le projet a des modifications non enregistrées. Que faire ?");
                ui.horizontal(|ui| {
                    enregistrer = ui.button("Enregistrer").clicked();
                    perdre = ui.button("Ne pas enregistrer").clicked();
                    annuler = ui.button("Annuler").clicked() || ui.input(|i| i.key_pressed(Key::Escape));
                });
            });
        if enregistrer {
            match self.projet.chemin.clone() {
                Some(c) => {
                    self.enregistrer(&c);
                    if !self.modifie_ouvert() {
                        let r = self.confirmation.take().expect("confirmation en attente");
                        self.remplacer(r);
                    }
                }
                None => {
                    // Pas encore de fichier : « Enregistrer sous », puis l'action en attente
                    // (Nouveau ou Ouvrir) reprend si l'enregistrement réussit.
                    let r = self.confirmation.take();
                    self.executer(ctx, Act::EnregistrerSous);
                    if let Some(d) = &mut self.dialogue {
                        d.puis = r;
                    }
                }
            }
        } else if perdre {
            let r = self.confirmation.take().expect("confirmation en attente");
            self.remplacer(r);
        } else if annuler {
            self.confirmation = None;
        }
    }

    // ----------------------------------------------------------- mises à jour

    /// Aide, « Rechercher des mises à jour ».
    fn rechercher_mise_a_jour(&mut self) {
        if self.maj.disponible.is_some() {
            self.maj.banniere = true;
        } else {
            self.maj.verifier(true);
            self.notifier(Niveau::Info, "Recherche de mises à jour…".to_string());
        }
    }

    /// Récupère les résultats des fils de vérification et d'installation (à chaque image).
    fn sonder_mise_a_jour(&mut self, ctx: &egui::Context) {
        for e in self.maj.sonder() {
            use crate::mise_a_jour::Evenement;
            match e {
                Evenement::Disponible(_) => {}
                Evenement::ADejour => self.notifier(Niveau::Succes, format!("Projekt est à jour (version {})", crate::version())),
                Evenement::Erreur(e) => self.notifier(Niveau::Avertissement, format!("Recherche de mises à jour impossible : {e}")),
                Evenement::InstallationEchouee(e) => self.notifier(Niveau::Erreur, format!("Mise à jour impossible : {e}")),
                Evenement::InstallationReussie => self.relancer_apres_installation(ctx),
            }
        }
    }

    /// Nouvelle version en place : ferme la fenêtre, puis `lancer` démarre la nouvelle version
    /// avec le même projet. Un projet modifié mais non enregistré revient par l'enregistrement
    /// automatique (sans chemin passé en argument, la session est rechargée).
    fn relancer_apres_installation(&mut self, ctx: &egui::Context) {
        let Some(dossier) = self.maj.dossier_app().map(Path::to_path_buf) else { return };
        let exe = dossier.join(crate::mise_a_jour::installation::nom_executable());
        let projet = if self.modifie_ouvert() { None } else { self.principal().chemin.clone() };
        crate::mise_a_jour::demander_relance(crate::mise_a_jour::programme_de_relance(&dossier, &exe), projet);
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// « Installer et redémarrer » : propose d'enregistrer d'abord si le projet est modifié.
    fn demander_installation(&mut self) {
        self.envoyer_code(true);
        if self.modifie_ouvert() {
            self.maj_confirmation = true;
        } else {
            self.lancer_installation();
        }
    }

    fn lancer_installation(&mut self) {
        if let Err(e) = self.maj.installer() {
            self.notifier(Niveau::Erreur, format!("Mise à jour impossible : {e}"));
        }
    }

    /// Bandeau discret sous le menu : version disponible, ou progression de l'installation.
    fn bandeau_mise_a_jour(&mut self, ui: &mut egui::Ui) {
        let (mut notes, mut installer, mut page, mut plus_tard, mut ignorer) = (false, false, false, false, false);
        let version = self.maj.disponible.as_ref().map(|m| m.version.clone()).unwrap_or_default();
        let installable = self.maj.installation_possible();
        ui.horizontal(|ui| {
            if let Some(p) = self.maj.progression() {
                ui.spinner();
                ui.label(format!("Mise à jour vers Projekt {version} : {}", p.etape().libelle()));
                if p.etape() == crate::mise_a_jour::Etape::Telechargement {
                    ui.add(egui::ProgressBar::new(p.fraction()).desired_width(220.0).show_percentage());
                    ui.label(RichText::new(format!("{:.1} Mo", p.octets_recus() as f64 / 1_048_576.0)).color(theme::TEXTE_DOUX));
                }
                return;
            }
            ui.label(RichText::new(format!("Projekt {version} est disponible")).color(theme::ACCENT).strong());
            notes = ui.button("Notes").on_hover_text("Nouveautés de cette version").clicked();
            if installable {
                installer = ui.button("Installer et redémarrer").on_hover_text("Télécharge, vérifie la signature, remplace les fichiers, puis relance Projekt avec le même projet").clicked();
            } else {
                page = ui.button("Page de téléchargement").on_hover_text("Cette installation ne peut pas être mise à jour sur place").clicked();
            }
            plus_tard = ui.button("Plus tard").clicked();
            ignorer = ui.button("Ignorer cette version").on_hover_text("Le bandeau ne reviendra pas pour cette version").clicked();
        });
        if notes {
            self.maj.notes_ouvertes = !self.maj.notes_ouvertes;
        }
        if installer {
            self.demander_installation();
        }
        if page && let Err(e) = crate::mise_a_jour::ouvrir_page(&self.maj.page()) {
            self.signaler(e);
        }
        if plus_tard {
            self.maj.plus_tard();
        }
        if ignorer && let Err(e) = self.maj.ignorer() {
            self.signaler(e);
        }
    }

    /// Fenêtre des notes de la version (markdown simple : titres, listes, texte).
    fn fenetre_notes_mise_a_jour(&mut self, ctx: &egui::Context) {
        if !self.maj.notes_ouvertes {
            return;
        }
        let Some(m) = self.maj.disponible.clone() else {
            self.maj.notes_ouvertes = false;
            return;
        };
        let mut ouverte = true;
        egui::Window::new(format!("Notes de Projekt {}", m.version)).open(&mut ouverte).default_width(460.0).show(ctx, |ui| {
            if !m.date.is_empty() {
                ui.label(RichText::new(&m.date).color(theme::TEXTE_DOUX));
            }
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                if m.notes.trim().is_empty() {
                    ui.label("Pas de notes pour cette version.");
                }
                for ligne in m.notes.lines() {
                    let t = ligne.trim_end();
                    if let Some(titre) = t.trim_start().strip_prefix('#') {
                        ui.label(RichText::new(titre.trim_start_matches('#').trim()).strong());
                    } else if let Some(item) = t.trim_start().strip_prefix("- ").or_else(|| t.trim_start().strip_prefix("* ")) {
                        ui.label(format!("•  {item}"));
                    } else if t.is_empty() {
                        ui.add_space(4.0);
                    } else {
                        ui.label(t);
                    }
                }
            });
        });
        self.maj.notes_ouvertes = ouverte;
    }

    /// Projet modifié au moment d'installer : enregistrer d'abord ?
    fn fenetre_confirmation_mise_a_jour(&mut self, ctx: &egui::Context) {
        if !self.maj_confirmation {
            return;
        }
        let (mut enregistrer, mut sans, mut annuler) = (false, false, false);
        egui::Window::new("Modifications non enregistrées")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label("Le projet a des modifications non enregistrées. Les enregistrer avant d'installer la mise à jour ?");
                ui.horizontal(|ui| {
                    enregistrer = ui.button("Enregistrer et installer").clicked();
                    sans = ui.button("Installer sans enregistrer").on_hover_text("Les modifications reviennent au redémarrage (enregistrement automatique)").clicked();
                    annuler = ui.button("Annuler").clicked() || ui.input(|i| i.key_pressed(Key::Escape));
                });
            });
        if enregistrer {
            match self.projet.chemin.clone() {
                Some(c) => {
                    self.enregistrer(&c);
                    if !self.modifie_ouvert() {
                        self.maj_confirmation = false;
                        self.lancer_installation();
                    }
                }
                None => {
                    self.maj_confirmation = false;
                    self.notifier(Niveau::Avertissement, "Ce projet n'a pas encore de fichier : Fichier, Enregistrer sous, puis relancer l'installation".to_string());
                }
            }
        } else if sans {
            self.maj_confirmation = false;
            self.lancer_installation();
        } else if annuler {
            self.maj_confirmation = false;
        }
    }

    // ---------------------------------------------------------------- actions

    fn executer(&mut self, ctx: &egui::Context, act: Act) {
        match act {
            Act::Nouveau => self.demander_remplacement(Remplacement::Nouveau),
            Act::Ouvrir => {
                let base = self
                    .projet
                    .chemin
                    .clone()
                    .or_else(|| dirs::document_dir().map(|d| d.join("projet.projekt")))
                    .unwrap_or_else(|| "projet.projekt".into());
                self.dialogue = Some(Dialogue { ouvrir: true, chemin: base.to_string_lossy().into_owned(), puis: None });
            }
            Act::Enregistrer => match self.projet.chemin.clone() {
                Some(c) => self.enregistrer(&c),
                None => self.executer(ctx, Act::EnregistrerSous),
            },
            Act::EnregistrerSous => {
                let base = self
                    .projet
                    .chemin
                    .clone()
                    .or_else(|| dirs::document_dir().map(|d| d.join("projet.projekt")))
                    .unwrap_or_else(|| "projet.projekt".into());
                self.dialogue = Some(Dialogue { ouvrir: false, chemin: base.to_string_lossy().into_owned(), puis: None });
            }
            Act::Annuler => {
                self.envoyer_code(true);
                if let Err(e) = self.projet.history.undo() {
                    self.signaler(e.to_string());
                }
            }
            Act::Retablir => {
                self.envoyer_code(true);
                if let Err(e) = self.projet.history.redo() {
                    self.signaler(e.to_string());
                }
            }
            Act::BasculerSortie(n) => {
                let f = self.sorties.entry(n).or_default();
                f.ouverte = !f.ouverte;
                f.plein_ecran &= f.ouverte;
            }
            Act::PleinEcranSortie(n) => {
                let f = self.sorties.entry(n).or_default();
                f.ouverte = true;
                f.plein_ecran = !f.plein_ecran;
            }
            Act::PleinEcran => {
                let noeuds = self.noeuds_sortie();
                let ouvertes: Vec<NodeId> = noeuds.iter().copied().filter(|n| self.sorties.get(n).is_some_and(|f| f.ouverte)).collect();
                let cibles = if ouvertes.is_empty() { noeuds.into_iter().take(1).collect() } else { ouvertes };
                let plein = !cibles.iter().all(|n| self.sorties.get(n).is_some_and(|f| f.plein_ecran));
                for n in cibles {
                    *self.sorties.entry(n).or_default() = FenetreSortie { ouverte: true, plein_ecran: plein };
                }
            }
            Act::OuvrirSorties => {
                for n in self.noeuds_sortie() {
                    self.sorties.entry(n).or_default().ouverte = true;
                }
            }
            Act::ChoisirEcran(n, i) => {
                let cmd = Command::SetParam { node: n, param: "ecran".into(), value: ParamValue::Int(i) };
                if let Err(e) = appliquer(&mut self.projet.history, cmd, None) {
                    self.signaler(e);
                }
            }
            Act::Redetecter => self.ecrans = ecrans::detecter(),
            Act::Grouper => self.grouper(),
            Act::Degrouper => self.degrouper(),
            Act::Ranger => self.ranger(),
            Act::Niveau(n) => self.aller_au_niveau(n),
            Act::ExporterComposant(c) => {
                let nom = self.projet.history.graph().node(c).map(|n| n.nom.clone()).unwrap_or_default();
                let base = dirs::document_dir().unwrap_or_default().join(format!("{nom}.{}", projekt_graph::composant::EXTENSION));
                self.dialogue_composant = Some(DialogueComposant { exporter: Some(c), chemin: base.to_string_lossy().into_owned() });
            }
            Act::EnregistrerComposant(c) => match bibliotheque::enregistrer_dans(self.projet.history.graph(), c, &self.config.composants()) {
                Ok(p) => self.signaler(format!("Composant enregistré dans la bibliothèque : {}", p.display())),
                Err(e) => self.signaler(e),
            },
            Act::Importer(p) => self.importer(&p),
            Act::ImporterFichier => {
                let base = self.config.composants().join(format!("composant.{}", projekt_graph::composant::EXTENSION));
                self.dialogue_composant = Some(DialogueComposant { exporter: None, chemin: base.to_string_lossy().into_owned() });
            }
            Act::Copier => self.copier(ctx, false),
            Act::Couper => self.copier(ctx, true),
            Act::Coller => ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
            Act::Dupliquer => self.dupliquer(),
            Act::ToutSelectionner => self.tout_selectionner(),
            Act::Encadrer => self.encadrer_selection(),
            Act::AjouterCommentaire(genre) => {
                let c = self.transform.inverse() * self.rect_editeur.center();
                let taille = if genre == GenreCommentaire::Note { [220.0, 120.0] } else { [420.0, 280.0] };
                let mut commentaire = projekt_graph::Commentaire::nouveau(genre, [c.x - taille[0] / 2.0, c.y - taille[1] / 2.0], taille);
                commentaire.parent = self.niveau();
                if let Err(e) = appliquer(&mut self.projet.history, Command::AddComment { commentaire }, None) {
                    self.signaler(e);
                }
            }
            Act::Cadrer => self.cadrer(true),
            Act::Tout => self.cadrer(false),
            Act::BasculerPause => self.basculer_pause(),
            Act::Aide => self.aide = !self.aide,
            Act::RechercherMiseAJour => self.rechercher_mise_a_jour(),
            Act::LecteurLecture(n) => self.commande_lecteur(n, "lecture", 0.0),
            Act::LecteurPause(n) => self.commande_lecteur(n, "pause", 0.0),
            Act::LecteurAller(n, t) => self.commande_lecteur(n, "aller_a", t),
            Act::AjouterNoeud(kind) => {
                let pos = self.centre_editeur();
                self.creer_noeud(&kind, pos, None);
            }
            Act::Bibliotheque => self.ouvrir_bibliotheque(),
            Act::ArborescenceAffichee => {
                self.mep.gauche_ouvert = true;
                self.mep.onglet_gauche = crate::mise_en_page::Gauche::Arborescence;
            }
            Act::Resolution(resolution) => {
                if let Err(e) = appliquer(&mut self.projet.history, Command::SetResolution { resolution }, None) {
                    self.signaler(e);
                }
            }
        }
    }

    /// Commande envoyée au Lecteur audio (lecture, pause, aller à une position en secondes).
    fn commande_lecteur(&mut self, n: NodeId, nom: &str, valeur: f32) {
        if let Err(e) = self.moteur.commande(n, nom, valeur) {
            self.notifier(Niveau::Avertissement, format!("Lecteur audio : {e}"));
        }
    }

    fn enregistrer(&mut self, chemin: &std::path::Path) {
        self.envoyer_code(true);
        // Le projet principal modifié pendant une scène est enregistré dans son propre fichier.
        match enregistrer_document(&mut self.projet, &mut self.principal, Some(chemin)) {
            Ok(c) => self.signaler(format!("Enregistré : {}", c.display())),
            Err(e) => self.signaler(e),
        }
    }

    fn valider_dialogue(&mut self) {
        let Some(d) = self.dialogue.take() else { return };
        let mut chemin = PathBuf::from(d.chemin.trim());
        if chemin.extension().is_none() {
            chemin.set_extension("projekt");
        }
        if d.ouvrir {
            self.demander_remplacement(Remplacement::Ouvrir(chemin));
        } else {
            self.enregistrer(&chemin);
            if let Some(r) = d.puis {
                if self.modifie_ouvert() {
                    // Échec de l'enregistrement (message déjà affiché) : la question est reposée.
                    self.confirmation = Some(r);
                } else {
                    self.remplacer(r);
                }
            }
        }
    }

    fn envoyer_code(&mut self, force: bool) {
        if let Some(e) = self.tampon_code.envoyer(&mut self.projet.history, Instant::now(), force) {
            self.signaler(e);
        }
    }

    // ------------------------------------------------------------ raccourcis

    fn raccourcis(&mut self, ctx: &egui::Context) -> Vec<Act> {
        let mut actes = vec![];
        let texte = ctx.egui_wants_keyboard_input();
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || (!texte && i.consume_key(Modifiers::COMMAND, Key::Y)) {
                if !texte {
                    actes.push(Act::Retablir);
                }
            } else if !texte && i.consume_key(Modifiers::COMMAND, Key::Z) {
                actes.push(Act::Annuler);
            }
            if i.consume_key(Modifiers::COMMAND, Key::S) {
                actes.push(Act::Enregistrer);
            }
            if i.consume_key(Modifiers::COMMAND, Key::O) {
                actes.push(Act::Ouvrir);
            }
            if i.consume_key(Modifiers::COMMAND, Key::N) {
                actes.push(Act::Nouveau);
            }
            if i.key_pressed(Key::F11) {
                actes.push(Act::PleinEcran);
            }
            if i.consume_key(Modifiers::NONE, Key::F1)
                || (!texte
                    && i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::Text(t) if t == "?")))
            {
                actes.push(Act::Aide);
            }
            if i.consume_key(Modifiers::COMMAND, Key::B) {
                actes.push(Act::Bibliotheque);
            }
            if i.consume_key(Modifiers::COMMAND, Key::E) {
                actes.push(Act::ArborescenceAffichee);
            }
            if !texte && i.consume_key(Modifiers::NONE, Key::Space) {
                actes.push(Act::BasculerPause);
            }
        });
        actes
    }

    /// Nœuds visés par les opérations de groupe (copier, dupliquer, supprimer, grouper…) :
    /// ceux de la sélection qui sont dans le composant affiché.
    fn noeuds_selectionnes(&self) -> Vec<NodeId> {
        let g = self.projet.history.graph();
        let niveau = self.niveau();
        self.selection.iter().copied().filter(|n| g.node(*n).is_some_and(|x| x.parent == niveau)).collect()
    }

    /// Copie la sélection dans le presse-papiers système (JSON) ; `couper` la supprime ensuite.
    fn copier(&mut self, ctx: &egui::Context, couper: bool) {
        let ids = self.noeuds_selectionnes();
        match presse_papiers::copier(self.projet.history.graph(), &ids) {
            Some(p) => {
                ctx.copy_text(p.vers_json());
                self.signaler(format!("{} nœud(s) copié(s)", p.noeuds.len()));
                if couper {
                    self.supprimer_selection();
                }
            }
            None => self.signaler("Rien à copier : aucun nœud sélectionné"),
        }
    }

    /// Position de la souris dans le repère du graphe (centre de l'éditeur à défaut).
    fn point_graphe(&self, ctx: &egui::Context) -> [f32; 2] {
        let ecran = ctx.input(|i| i.pointer.hover_pos()).filter(|p| self.rect_editeur.contains(*p)).unwrap_or(self.rect_editeur.center());
        let p = self.transform.inverse() * ecran;
        [p.x, p.y]
    }

    /// Colle un texte du presse-papiers : un seul lot, donc une seule annulation.
    fn coller(&mut self, ctx: &egui::Context, texte: &str) {
        let Some(presse) = Presse::depuis_json(texte) else {
            self.signaler("Le presse-papiers ne contient pas de nœuds Projekt");
            return;
        };
        let ancre = self.point_graphe(ctx);
        let niveau = self.niveau();
        self.appliquer_collage(presse_papiers::commande_coller_dans(self.projet.history.graph(), &presse, ancre, niveau));
    }

    fn dupliquer(&mut self) {
        let ids = self.noeuds_selectionnes();
        self.appliquer_collage(presse_papiers::commande_dupliquer(self.projet.history.graph(), &ids, [40.0, 40.0]));
    }

    fn appliquer_collage(&mut self, collage: Option<(Command, Vec<NodeId>)>) {
        let Some((cmd, ids)) = collage else { return };
        match appliquer(&mut self.projet.history, cmd, None) {
            Ok(_) => {
                self.selection_manuelle = ids.clone();
                self.selection = ids;
            }
            Err(e) => self.signaler(e),
        }
    }

    fn tout_selectionner(&mut self) {
        self.selection_manuelle = self.projet.history.graph().enfants(self.niveau()).map(|n| n.id).collect();
        self.selection = self.selection_manuelle.clone();
    }

    fn encadrer_selection(&mut self) {
        let ids = self.noeuds_selectionnes();
        match sync::commande_encadrer(self.projet.history.graph(), &ids, "Cadre") {
            Some(cmd) => {
                if let Err(e) = appliquer(&mut self.projet.history, cmd, None) {
                    self.signaler(e);
                }
            }
            None => self.signaler("Sélectionnez des nœuds à encadrer"),
        }
    }

    /// Cadre la sélection (ou tout si `selection` est faux ou si rien n'est sélectionné).
    fn cadrer(&mut self, selection: bool) {
        let g = self.projet.history.graph();
        let niveau = self.niveau();
        let ids: Vec<NodeId> = match (selection, self.noeuds_selectionnes()) {
            (true, s) if !s.is_empty() => s,
            _ => g.enfants(niveau).map(|n| n.id).collect(),
        };
        let mut boite = sync::boite_noeuds(g, &ids);
        if !selection || self.selection.is_empty() {
            for c in g.commentaires().filter(|c| c.parent == niveau) {
                let (a, b) = (c.position, [c.position[0] + c.taille[0], c.position[1] + c.taille[1]]);
                boite = Some(match boite {
                    None => (a, b),
                    Some((m, x)) => ([m[0].min(a[0]), m[1].min(a[1])], [x[0].max(b[0]), x[1].max(b[1])]),
                });
            }
        }
        let zone = self.rect_editeur;
        if zone.width() < 10.0 || zone.height() < 10.0 {
            return;
        }
        let Some((min, max)) = boite else {
            // Niveau vide : vue à l'échelle 1, l'origine du graphe au centre (les premiers nœuds
            // ne doivent pas apparaître à un zoom resté d'un autre niveau).
            if !selection {
                self.cible_vue = Some(TSTransform::new(zone.center().to_vec2(), 1.0));
            }
            return;
        };
        let (w, h) = ((max[0] - min[0]).max(1.0), (max[1] - min[1]).max(1.0));
        let echelle = (zone.width() * 0.9 / w).min(zone.height() * 0.9 / h).clamp(vue::ZOOM_MIN, 1.5);
        let centre = vec2((min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0);
        self.cible_vue = Some(TSTransform::new(zone.center().to_vec2() - centre * echelle, echelle));
    }

    /// Barre d'outils des aperçus : mode (mémorisé) et pause de l'animation du projet.
    fn fenetre_aide(&mut self, ctx: &egui::Context) {
        if self.aide && !aide::fenetre(ctx) {
            self.aide = false;
        }
    }

    fn supprimer_selection(&mut self) {
        let ids = self.noeuds_selectionnes();
        if ids.is_empty() {
            return;
        }
        let cmd = sync::commande_supprimer(&ids);
        match appliquer(&mut self.projet.history, cmd, None) {
            Ok(_) => {
                self.selection.clear();
                self.selection_manuelle.clear();
            }
            Err(e) => self.signaler(e),
        }
    }

    // ------------------------------------------------------------------ vues

    fn menu(&mut self, ui: &mut egui::Ui) -> Vec<Act> {
        let mut actes = vec![];
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("Fichier", |ui| {
                for (t, a) in [("Nouveau", Act::Nouveau), ("Ouvrir…", Act::Ouvrir), ("Enregistrer", Act::Enregistrer), ("Enregistrer sous…", Act::EnregistrerSous)] {
                    if ui.button(t).clicked() {
                        actes.push(a);
                        ui.close();
                    }
                }
            });
            ui.menu_button("Édition", |ui| {
                if ui.add_enabled(self.projet.history.can_undo(), egui::Button::new("Annuler  (Ctrl+Z)")).clicked() {
                    actes.push(Act::Annuler);
                    ui.close();
                }
                if ui.add_enabled(self.projet.history.can_redo(), egui::Button::new("Rétablir  (Ctrl+Maj+Z)")).clicked() {
                    actes.push(Act::Retablir);
                    ui.close();
                }
                ui.separator();
                let a_selection = !self.selection.is_empty();
                for (t, a, actif) in [
                    ("Copier  (Ctrl+C)", Act::Copier, a_selection),
                    ("Couper  (Ctrl+X)", Act::Couper, a_selection),
                    ("Coller  (Ctrl+V)", Act::Coller, true),
                    ("Dupliquer  (Ctrl+D)", Act::Dupliquer, a_selection),
                    ("Tout sélectionner  (Ctrl+A)", Act::ToutSelectionner, true),
                    ("Ranger les nœuds  (Ctrl+R)", Act::Ranger, true),
                    ("Encadrer la sélection", Act::Encadrer, a_selection),
                    ("Ajouter une note", Act::AjouterCommentaire(GenreCommentaire::Note), true),
                    ("Ajouter un cadre", Act::AjouterCommentaire(GenreCommentaire::Cadre), true),
                ] {
                    if ui.add_enabled(actif, egui::Button::new(t)).clicked() {
                        actes.push(a);
                        ui.close();
                    }
                }
            });
            ui.menu_button("Vue", |ui| {
                ui.checkbox(&mut self.mep.gauche_ouvert, "Panneau de gauche")
                    .on_hover_text("Bibliothèque et arborescence");
                for (t, a, aide) in [
                    (
                        "Bibliothèque de nœuds  (Ctrl+B)",
                        Act::Bibliotheque,
                        "Ouvre la bibliothèque et sa recherche",
                    ),
                    (
                        "Arborescence  (Ctrl+E)",
                        Act::ArborescenceAffichee,
                        "Ouvre l'arbre du projet",
                    ),
                ] {
                    if ui.button(t).on_hover_text(aide).clicked() {
                        actes.push(a);
                        ui.close();
                    }
                }
                ui.checkbox(&mut self.afficher_couts, "Coût GPU sur les nœuds")
                    .on_hover_text("Petit badge de temps GPU mesuré sur chaque nœud, coloré selon sa part du budget d'une image");
                ui.checkbox(&mut self.fenetre_performance, "Panneau Performance")
                    .on_hover_text("Temps GPU par image et par nœud, trié par coût");
                ui.separator();
                for (t, a) in [("Cadrer la sélection  (F)", Act::Cadrer), ("Tout cadrer  (Accueil)", Act::Tout)] {
                    if ui.button(t).clicked() {
                        actes.push(a);
                        ui.close();
                    }
                }
            });
            ui.menu_button("Aide", |ui| {
                if ui
                    .button("Raccourcis clavier  (F1)")
                    .on_hover_text("Liste des raccourcis par thème")
                    .clicked()
                {
                    actes.push(Act::Aide);
                    ui.close();
                }
                ui.separator();
                if ui
                    .add_enabled(!self.maj.verification_en_cours() && !self.maj.en_installation(), egui::Button::new("Rechercher des mises à jour…"))
                    .on_hover_text("Interroge projekt.jibaymcs.fr et dit si une version plus récente existe")
                    .clicked()
                {
                    actes.push(Act::RechercherMiseAJour);
                    ui.close();
                }
                let mut verifier = self.maj.prefs.verifier;
                if ui
                    .checkbox(&mut verifier, "Vérifier les mises à jour au démarrage")
                    .on_hover_text("Contacte projekt.jibaymcs.fr au lancement, en arrière-plan. Sans accès réseau, rien ne s'affiche.")
                    .changed()
                    && let Err(e) = self.maj.regler_verification(verifier)
                {
                    self.signaler(e);
                }
                ui.separator();
                ui.label(RichText::new(format!("Projekt {}", crate::version())).color(theme::TEXTE_DOUX));
            });
            ui.menu_button("Composant", |ui| {
                let g = self.projet.history.graph();
                let selection = self.noeuds_selectionnes();
                let composant = selection.iter().copied().find(|n| g.est_composant(*n));
                let entrees: [(&str, Option<Act>); 5] = [
                    ("Grouper la sélection  (Ctrl+G)", (!selection.is_empty()).then_some(Act::Grouper)),
                    ("Dégrouper  (Ctrl+Maj+G)", composant.map(|_| Act::Degrouper)),
                    ("Entrer dans le composant", composant.map(|c| Act::Niveau(Some(c)))),
                    ("Enregistrer dans la bibliothèque", composant.map(Act::EnregistrerComposant)),
                    ("Exporter dans un fichier…", composant.map(Act::ExporterComposant)),
                ];
                for (t, a) in entrees {
                    let actif = a.is_some();
                    if ui.add_enabled(actif, egui::Button::new(t)).clicked()
                        && let Some(a) = a
                    {
                        actes.push(a);
                        ui.close();
                    }
                }
                if self.niveau().is_some() && ui.button("Remonter au niveau parent").clicked() {
                    actes.push(Act::Niveau(self.niveau().and_then(|c| self.projet.history.graph().parent_de(c))));
                    ui.close();
                }
                ui.separator();
                ui.label("Bibliothèque");
                let liste = bibliotheque::lister(&self.config.composants());
                if liste.is_empty() {
                    ui.weak("Vide (Enregistrer dans la bibliothèque)");
                }
                for e in liste {
                    if ui.button(&e.nom).on_hover_text(e.chemin.display().to_string()).clicked() {
                        actes.push(Act::Importer(e.chemin));
                        ui.close();
                    }
                }
                if ui.button("Importer un fichier…").clicked() {
                    actes.push(Act::ImporterFichier);
                    ui.close();
                }
            });
            ui.menu_button("Sortie", |ui| {
                let g = self.projet.history.graph();
                let sorties = self.noeuds_sortie();
                ui.label("Fenêtres de sortie (une par nœud Sortie écran)");
                if sorties.is_empty() {
                    ui.weak("Aucun nœud Sortie écran dans le projet");
                }
                for n in &sorties {
                    let f = self.sorties.get(n).copied().unwrap_or_default();
                    ui.horizontal(|ui| {
                        let mut ouverte = f.ouverte;
                        let nom = g.chemin(*n).unwrap_or_default();
                        if ui.checkbox(&mut ouverte, nom).changed() {
                            actes.push(Act::BasculerSortie(*n));
                        }
                        let mut plein = f.plein_ecran;
                        if ui.checkbox(&mut plein, "Plein écran").changed() {
                            actes.push(Act::PleinEcranSortie(*n));
                        }
                        if let Some(i) = choix_ecran(ui, ("ecran-menu", n.0), &self.ecrans, self.ecran_de(*n)) {
                            actes.push(Act::ChoisirEcran(*n, i));
                        }
                    });
                }
                if !sorties.is_empty() {
                    if ui.button("Ouvrir toutes les sorties").clicked() {
                        actes.push(Act::OuvrirSorties);
                    }
                    if ui.button("Plein écran  (F11)").clicked() {
                        actes.push(Act::PleinEcran);
                    }
                }
                ui.separator();
                ui.label("Écrans détectés");
                for e in &self.ecrans {
                    ui.weak(e.libelle());
                }
                if ui.button("Détecter les écrans").clicked() {
                    actes.push(Act::Redetecter);
                }
                ui.separator();
                let actuelle = g.resolution();
                ui.label(format!("Résolution du projet ({}x{})", actuelle[0], actuelle[1]));
                for r in RESOLUTIONS {
                    if ui.radio(actuelle == r, format!("{}x{}", r[0], r[1])).clicked() && actuelle != r {
                        actes.push(Act::Resolution(r));
                    }
                }
            });
        });
        actes
    }

    fn barre_etat(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let g = self.projet.history.graph();
            let tip = |r: egui::Response, t: &str| {
                r.on_hover_text(t);
            };
            tip(
                ui.label(RichText::new("Révision").color(theme::TEXTE_DOUX)),
                "Numéro de révision du graphe : augmente à chaque modification",
            );
            tip(
                ui.label(RichText::new(format!("{}", g.revision())).monospace()),
                "Numéro de révision du graphe",
            );
            ui.separator();
            tip(
                ui.label(format!("{} nœuds", g.nodes().count())),
                "Nœuds du projet, tous niveaux confondus",
            );
            tip(
                ui.label(
                    RichText::new(format!("{} liens", g.links().count())).color(theme::TEXTE_DOUX),
                ),
                "Fils entre les nœuds",
            );
            ui.separator();
            tip(
                ui.label(RichText::new(&self.adaptateur).color(theme::TEXTE_DOUX)),
                "Carte graphique et API utilisées pour le rendu",
            );
            ui.separator();
            self.indicateur_gpu(ui);
            ui.separator();
            if self.source_effective() == SourceTransport::Audio {
                tip(
                    ui.label(RichText::new("Transport : lecteur audio").color(theme::TEXTE_DOUX)),
                    "Le transport affiché dans la barre d'outils est le lecteur audio",
                );
            } else {
                self.indicateur_ableton(ui);
            }
            if !self.ports_occupes.is_empty() {
                ui.separator();
                let texte = format!(
                    "Autre instance : port {} occupé",
                    self.ports_occupes.join(", ")
                );
                tip(
                    ui.label(RichText::new(texte).color(theme::AVERTISSEMENT)),
                    "Un autre Projekt tient déjà ce port réseau : cette instance ne le reçoit pas",
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                tip(
                    ui.label(RichText::new(format!("Projekt {}", crate::version())).color(theme::TEXTE_DOUX)),
                    "Version de Projekt",
                );
            });
        });
    }

    /// Temps GPU par image et cadence réelle de la sortie (distincte de celle de l'interface).
    fn indicateur_gpu(&mut self, ui: &mut egui::Ui) {
        let sortie = self.moteur.cadence_sortie();
        let reponse = match (self.moteur.mesure_gpu_disponible(), self.moteur.gpu_image()) {
            (true, Some(d)) => {
                let ms = d.as_secs_f32() * 1000.0;
                // Image courante entièrement réutilisée (pause, scène statique) : valeur ancienne.
                let ancienne = if self.moteur.gpu_image_courante() { "" } else { " (dernière mesure)" };
                ui.label(
                    RichText::new(format!("GPU {ms:5.2} ms{ancienne} · sortie {sortie:3.0} i/s"))
                        .monospace()
                        .color(crate::performance::couleur_part(crate::performance::part_budget(ms))),
                )
            }
            (true, None) => ui.label(RichText::new("GPU … · sortie").monospace().color(theme::TEXTE_DOUX)),
            (false, _) => ui.label(RichText::new(format!("GPU n/d · sortie {sortie:3.0} i/s")).monospace().color(theme::TEXTE_DOUX)),
        };
        let reponse = reponse.on_hover_text(format!(
            "GPU des nœuds recalculés (dernière image qui en a recalculé, « dernière mesure » si l'image courante n'a rien recalculé) plus la réduction des aperçus, hors présentation egui (lecture différée, sans attente du GPU), et cadence réelle de la sortie : \
             nouvelles images produites par seconde, distincte des {:.0} i/s de l'interface.\nMode : {}. Clic : panneau Performance.",
            self.fps,
            self.moteur.mode_mesure_gpu()
        ));
        if reponse.interact(egui::Sense::click()).clicked() {
            self.fenetre_performance = !self.fenetre_performance;
        }
    }

    /// Panneau « Arborescence » : l'arbre du projet (composants et nœuds), avec recherche. Un clic
    /// sur un nœud y va et le cadre ; un clic sur un composant y entre. L'icône du composant
    /// ouvert est en couleur d'accent.
    fn arborescence(&mut self, ui: &mut egui::Ui) {
        ui.add(
            egui::TextEdit::singleline(&mut self.recherche_arbre)
                .hint_text("Rechercher un nœud…")
                .desired_width(f32::INFINITY),
        );
        ui.separator();
        let courant = self.niveau();
        let selection = self.selection.clone();
        let g = self.projet.history.graph();
        let filtre = self.recherche_arbre.trim().to_lowercase();
        let mut aller: Option<NodeId> = None;
        let mut racine = false;
        let mut lignes: Vec<(NodeId, String, Rect)> = Vec::new();
        let essai = self.essai.is_some();
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            if filtre.is_empty() {
                let r = ui.selectable_label(courant.is_none(), egui::RichText::new("Projet").strong());
                if r.clicked() {
                    racine = true;
                }
                ligne_arbre(ui, g, None, courant, &selection, 0, &mut aller, &mut lignes, essai);
            } else {
                let mut trouves: Vec<(NodeId, String)> = g
                    .nodes()
                    .filter(|n| n.nom.to_lowercase().contains(&filtre))
                    .map(|n| (n.id, g.chemin(n.id).unwrap_or_else(|| n.nom.clone())))
                    .collect();
                trouves.sort_by(|a, b| a.1.cmp(&b.1));
                if trouves.is_empty() {
                    ui.weak("Aucun résultat.");
                }
                for (id, chemin) in trouves {
                    let r = ui.selectable_label(selection.contains(&id), chemin.clone());
                    if essai && let Some(n) = g.node(id) {
                        lignes.push((id, n.nom.clone(), r.rect));
                    }
                    if r.clicked() {
                        aller = Some(id);
                    }
                }
            }
        });
        self.lignes_arbre = lignes;
        if racine {
            self.aller_au_niveau(None);
        } else if let Some(n) = aller {
            if self.projet.history.graph().est_composant(n) {
                self.aller_au_niveau(Some(n));
                self.selection_manuelle.clear();
            } else {
                self.aller_au_noeud(n);
            }
        }
    }

    /// Bouton flottant « Remonter » en haut à gauche de l'éditeur, dans un composant.
    fn bouton_remonter(&mut self, ctx: &egui::Context) {
        self.rect_remonter = None;
        if self.onglet != Onglet::Editeur || self.niveau().is_none() || self.rect_editeur.width() < 10.0 {
            return;
        }
        let nom = self.niveau().and_then(|c| self.projet.history.graph().node(c)).map(|n| n.nom.clone()).unwrap_or_default();
        let r = egui::Area::new(egui::Id::unique("bouton-remonter"))
            .order(egui::Order::Foreground)
            .fixed_pos(self.rect_editeur.left_top() + vec2(12.0, 12.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            theme::icone_composant(ui, theme::ACCENT);
                            ui.label(egui::RichText::new(&nom).strong());
                            ui.button("Remonter").on_hover_text("Sortir du composant (Retour arrière ou Échap)")
                        })
                        .inner
                    })
                    .inner
            });
        self.rect_remonter = self.essai.is_some().then(|| r.inner.rect);
        if r.inner.clicked() {
            self.remonter();
        }
    }

    fn editeur(&mut self, ui: &mut egui::Ui) {
        let id = egui::Id::unique(("projekt-snarl", self.niveau().map(|n| n.0)));
        let mut message = None;
        let mut entrer = None;
        let niveau = self.niveau();
        // Zone de l'éditeur à l'écran, prise AVANT le widget : le `rect` de la réponse de
        // SnarlWidget peut être infini (contenu), ce qui cassait le cadrage à l'entrée d'un
        // composant (translation infinie, éditeur noir).
        let zone_editeur = ui.available_rect_before_wrap();
        self.rect_editeur = zone_editeur;
        // Cadrage demandé (entrée dans un niveau, sélection depuis l'arborescence) : posé avant
        // l'éditeur, pour que la première image du niveau soit déjà cadrée et animée.
        let mut cadrage_auto_demande = false;
        if self.cadrer_tout && self.rect_editeur.width() > 10.0 {
            self.cadrer_tout = false;
            let focus = self.focus_apres.take().is_some();
            self.cadrer(focus);
            if let (Some(entrant), Some(cible)) = (self.transition.take(), self.cible_vue) {
                let depart = vue::zoomer_autour(cible, self.rect_editeur.center(), if entrant { 0.4 } else { 2.4 });
                self.animation_vue.demarrer(depart, cible);
            }
            cadrage_auto_demande = !focus;
        }
        let mut demandes: Vec<vue::Demande> = Vec::new();
        let mut titres = self.essai.as_ref().map(|_| Vec::new());
        let mut cadres = self.essai.as_ref().map(|_| Vec::new());
        let mut clique = None;
        {
            let mut vue = Vue {
                history: &mut self.projet.history,
                moteur: &self.moteur,
                apercus: &self.apercus,
                geste: self.geste,
                message: &mut message,
                recherche: &mut self.recherche_menu,
                transform: &mut self.transform,
                animation: &mut self.animation_vue,
                ctx: ui.ctx().clone(),
                cible: &mut self.cible_vue,
                courbes: &self.courbes,
                temps: self.reglages.horloge.temps(Instant::now()),
                surlignes: &self.selection_manuelle,
                niveau,
                entrer: &mut entrer,
                titres: titres.as_mut(),
                clique: &mut clique,
                cadres: cadres.as_mut(),
                demandes: &mut demandes,
                epingles: &self.epingles,
                afficher_couts: self.afficher_couts,
                silences: &self.silences,
            };
            SnarlWidget::new().id(id).style(vue::style_editeur()).show(&mut self.miroir.snarl, &mut vue, ui)
        };
        if let (Some(titres), Some(cadres)) = (titres.as_ref(), cadres.take()) {
            let g = self.projet.history.graph();
            let etat = essai::Etat {
                panneau: self.noeud_du_panneau().and_then(|n| g.node(n)).map(|n| n.nom.clone()),
                niveau: self.niveau().and_then(|c| g.node(c)).map_or_else(|| "Projet".to_string(), |n| n.nom.clone()),
                cadres,
                arbre: self.lignes_arbre.clone(),
                remonter: self.rect_remonter,
                source_audio: self.rect_source_audio,
            };
            if let Some(essai) = self.essai.as_mut()
                && let Err(e) = essai.ecrire_etat(zone_editeur, ui.ctx().pixels_per_point(), self.transform.scaling, titres, &etat)
            {
                eprintln!("aide d'essai : {e}");
            }
        }
        if let Some(m) = message {
            self.signaler(m);
        }
        let ctx_demandes = ui.ctx().clone();
        let suite = self.traiter_demandes(&ctx_demandes, demandes);
        for a in suite {
            self.executer(&ctx_demandes, a);
        }
        if cadrage_auto_demande {
            self.cadrage_auto = Some((self.rect_editeur, 30));
        } else if let Some((zone, reste)) = self.cadrage_auto {
            let action = ui.ctx().input(|i| {
                i.pointer.any_down() || i.smooth_scroll_delta != egui::Vec2::ZERO || i.zoom_delta() != 1.0 || !i.keys_down.is_empty()
            });
            if action || reste == 0 {
                self.cadrage_auto = None;
            } else {
                if zone != self.rect_editeur {
                    self.cadrer(false);
                }
                self.cadrage_auto = Some((self.rect_editeur, reste - 1));
                ui.ctx().request_repaint();
            }
        }
        if let Some(c) = entrer {
            self.aller_au_niveau(Some(c));
            return;
        }
        // Déplacements faits à la souris : un MoveNode par nœud, regroupés par geste.
        let g = self.projet.history.graph();
        self.selection_manuelle.retain(|n| g.node(*n).is_some());
        if let Err(e) = sync::appliquer_deplacements(&mut self.projet.history, &self.miroir, self.geste, &self.selection_manuelle) {
            self.signaler(e);
        }
        let de_l_editeur: Vec<NodeId> = egui_snarl::ui::get_selected_nodes(id, ui.ctx())
            .into_iter()
            .filter_map(|s| self.miroir.snarl.get_node(s).copied())
            .collect();
        let (bouton, clic, maj) = ui.input(|i| (i.pointer.any_down(), i.pointer.primary_clicked(), i.modifiers.shift));
        if de_l_editeur != self.selection_editeur {
            // Glisser un nœud de la sélection manuelle : le groupe reste sélectionné.
            let glisse = bouton && !de_l_editeur.is_empty() && de_l_editeur.iter().all(|n| self.selection_manuelle.contains(n));
            if !glisse {
                self.selection_manuelle.clear();
            }
            self.selection_editeur = de_l_editeur.clone();
        } else if clic && !maj && ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| self.rect_editeur.contains(p)) {
            // Clic dans le vide : l'éditeur n'avait rien à désélectionner, la sélection manuelle si.
            self.selection_manuelle.clear();
        }
        // Clic n'importe où sur un nœud (en-tête, corps, aperçu) : il prend le panneau de
        // paramètres, sans exiger de sélection précise. Maj+clic reste à l'éditeur, et un clic
        // sur un nœud d'une sélection multiple la garde (pour la déplacer ou l'éditer ensemble).
        if let Some(n) = clique
            && !maj
            && self.rect_editeur.contains(ui.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO))
            && !de_l_editeur.contains(&n)
            && !self.selection_manuelle.contains(&n)
        {
            self.selection_manuelle = vec![n];
        }
        // Un nœud qui vient d'être créé (menu, recherche Tab, collage) prend le focus.
        self.focus_nouveau_noeud();
        self.selection = if self.selection_manuelle.is_empty() { de_l_editeur } else { self.selection_manuelle.clone() };
    }

    /// Nœud montré par le panneau de paramètres : le nœud épinglé, sinon le dernier sélectionné.
    fn noeud_du_panneau(&self) -> Option<NodeId> {
        let g = self.projet.history.graph();
        self.fixe.filter(|f| g.node(*f).is_some()).or_else(|| self.selection.last().copied().filter(|n| g.node(*n).is_some()))
    }

    fn visionneuse(&self, ui: &mut egui::Ui) {
        let Some(n) = self.selection.last().copied() else {
            ui.centered_and_justified(|ui| ui.label("Sélectionnez un nœud dans l'éditeur pour l'afficher ici."));
            return;
        };
        let nom = self.projet.history.graph().node(n).map(|x| x.nom.clone()).unwrap_or_default();
        ui.label(egui::RichText::new(nom).strong());
        if let Some(e) = self.moteur.erreur(n) {
            ui.colored_label(Color32::from_rgb(255, 130, 130), e);
        }
        let zone = ui.available_rect_before_wrap();
        ui.painter().rect_filled(zone, 0.0, Color32::BLACK);
        match self.apercus.id(n) {
            Some(t) => {
                let (l, h) = self.moteur.taille(n).unwrap_or(self.moteur.resolution());
                let r = ajuster(zone, l as f32 / h as f32);
                ui.painter().image(t, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => {
                ui.painter().text(zone.center(), egui::Align2::CENTER_CENTER, "Ce nœud n'a pas de texture", egui::FontId::proportional(14.0), Color32::GRAY);
            }
        }
    }

    fn panneau_parametres(&mut self, ui: &mut egui::Ui) {
        self.rect_source_audio = None;
        ui.heading("Paramètres");
        if self.fixe.is_some_and(|f| self.projet.history.graph().node(f).is_none()) {
            self.fixe = None;
        }
        if self.fixe.is_none() {
            let plusieurs = self.noeuds_selectionnes();
            if plusieurs.len() > 1 {
                self.panneau_multiple(ui, &plusieurs);
                return;
            }
        }
        let Some(n) = self.noeud_du_panneau() else {
            ui.label("Aucun nœud sélectionné : cliquez sur un nœud, n'importe où.");
            return;
        };
        let Some(noeud) = self.projet.history.graph().node(n).cloned() else { return };
        let Some(def) = registry().get(&noeud.kind) else { return };
        if noeud.kind == "audio.analyse" && self.peripheriques_maj.is_none_or(|t| t.elapsed() >= Duration::from_secs(5)) {
            self.peripheriques_audio = projekt_audio::devices_by_kind();
            self.peripheriques_maj = Some(Instant::now());
        }
        let categorie = theme::categorie(&def.id, &def.categorie);
        let couleur = theme::couleur_categorie(categorie);
        egui::Frame::new()
            .fill(couleur.gamma_multiply(0.22))
            .stroke(egui::Stroke::new(1.0, couleur.gamma_multiply(0.7)))
            .corner_radius(egui::CornerRadius::same(7))
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (pastille, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter().rect_filled(pastille, 3.0, couleur);
                    ui.label(egui::RichText::new(categorie).strong().color(theme::TEXTE));
                    ui.label(egui::RichText::new(format!("{} ({})", def.libelle, def.id)).small().color(theme::TEXTE_DOUX));
                });
                self.champ_nom(ui, n, &noeud.nom);
                let mut epingle = self.fixe == Some(n);
                let aide = "Épingler : le panneau garde ce nœud, même si vous cliquez ailleurs.";
                if ui.toggle_value(&mut epingle, "Épingler le nœud dans le panneau").on_hover_text(aide).changed() {
                    self.fixe = epingle.then_some(n);
                }
                if let Some(chemin) = self.projet.history.graph().chemin(n).filter(|c| c.contains('/')) {
                    ui.label(egui::RichText::new(format!("Chemin : {chemin}")).small().color(theme::TEXTE_DOUX));
                }
            });
        ui.add_space(4.0);
        if self.produit_texture(n) {
            let mut epingle = self.epingles.contains(&n);
            let aide = "Garde cet aperçu animé dans les modes Sortie seule et Figés (Tous l'anime déjà, Au survol le suit à la souris).";
            if ui.checkbox(&mut epingle, "Aperçu en temps réel").on_hover_text(aide).changed() {
                if epingle {
                    self.epingles.insert(n);
                } else {
                    self.epingles.remove(&n);
                }
            }
            ui.add_space(4.0);
        }
        if noeud.kind == projekt_graph::composant::KIND_COMPOSANT {
            self.panneau_composant(ui, n);
            return;
        }
        if let Some(e) = self.moteur.erreur(n) {
            diagnostic(ui, "Erreur", e, theme::ERREUR, theme::ERREUR_TEXTE);
        }
        if let Some(i) = self.moteur.info(n) {
            ui.weak(i);
        }
        if let Some(a) = self.moteur.avertissement(n) {
            diagnostic(ui, "Avertissement", a, theme::AVERTISSEMENT, theme::AVERTISSEMENT);
        }
        // Modulations : paramètres liés à un canal, récapitulés en tête de panneau.
        if !noeud.liaisons.is_empty() {
            let g = self.projet.history.graph();
            egui::CollapsingHeader::new(egui::RichText::new(format!("Modulations ({})", noeud.liaisons.len())).strong().color(theme::MODULATION))
                .id_salt(("modulations", n.0))
                .default_open(true)
                .show(ui, |ui| {
                    for (param, l) in &noeud.liaisons {
                        let libelle = def.parametre(param).map_or(param.as_str(), |p| p.libelle.as_str());
                        ui.horizontal(|ui| {
                            theme::icone_modulation(ui, theme::MODULATION);
                            ui.label(egui::RichText::new(libelle).strong());
                            ui.label(egui::RichText::new(format!("<- {}", liaison::source_canal(g, l))).color(theme::MODULATION));
                            if let Some(v) = self.moteur.valeur_liee(n, param) {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.monospace(liaison::texte_valeur(v));
                                });
                            }
                        });
                    }
                });
        }
        ui.separator();
        let maintenant = Instant::now();
        let mut erreurs: Vec<String> = Vec::new();
        let mut actes_sortie: Vec<Act> = Vec::new();
        let mut expositions: Vec<Command> = Vec::new();
        let mut parcourir: Option<String> = None;
        // Paramètres exposables : ceux d'un nœud calculé contenu dans un composant.
        let parent = noeud.parent.filter(|_| !def.structurel);
        let exposes: BTreeMap<String, String> = parent
            .and_then(|c| self.projet.history.graph().node(c))
            .map(|c| c.exposes.iter().filter(|(_, e)| e.node == n).map(|(nom, e)| (e.param.clone(), nom.clone())).collect())
            .unwrap_or_default();
        egui::ScrollArea::vertical().show(ui, |ui| {
            let fixee = noeud.params.get(resolution::PARAM_RESOLUTION).cloned().unwrap_or(ParamValue::Int(0))
                == ParamValue::Int(resolution::ModeResolution::Fixee as i32);
            for groupe in GROUPES {
                let params: Vec<&ParamDef> = def
                    .parametres
                    .iter()
                    .filter(|p| groupe_de(&noeud.kind, p) == groupe)
                    // Largeur et hauteur ne servent qu'en résolution fixée.
                    .filter(|p| fixee || (p.id != resolution::PARAM_LARGEUR && p.id != resolution::PARAM_HAUTEUR))
                    .collect();
                if params.is_empty() {
                    continue;
                }
                egui::CollapsingHeader::new(egui::RichText::new(groupe).strong())
                    .id_salt(("groupe", n.0, groupe))
                    .default_open(groupe != "Résolution")
                    .show(ui, |ui| {
                for p in params {
                    // Largeur et hauteur ne servent qu'en résolution fixée.
                    if !fixee && (p.id == resolution::PARAM_LARGEUR || p.id == resolution::PARAM_HAUTEUR) {
                        continue;
                    }
                    if p.id == resolution::PARAM_RESOLUTION {
                        ui.separator();
                        if let Some((l, h)) = self.moteur.taille(n) {
                            ui.weak(format!("Texture : {l}x{h}"));
                        }
                    }
                    let courant = noeud.params.get(&p.id).cloned().unwrap_or_else(|| p.defaut.clone());
                    let fichier = crate::diagnostic_audio::mode_fichier(noeud.params.get("source"));
                    if noeud.kind == "audio.analyse" {
                        // La source se règle dans la liste « Son à analyser » (paramètre device).
                        if p.id == "source" {
                            continue;
                        }
                        // Les réglages du mode Fichier ne s'affichent qu'en mode Fichier.
                        if !fichier && matches!(p.id.as_str(), "fichier" | "lecture" | "boucle" | "muet") {
                            continue;
                        }
                    }
                    if matches!(noeud.kind.as_str(), "texture.shader" | "texture.glsl") && p.id == "code" {
                        self.editeur_code(ui, n, maintenant, noeud.kind == "texture.glsl");
                        continue;
                    }
                    if noeud.kind == "sortie.ecran" && p.id == "ecran" {
                        ui.label(&p.libelle);
                        if let Some(i) = choix_ecran(ui, ("ecran-panneau", n.0), &self.ecrans, self.ecran_de(n)) {
                            actes_sortie.push(Act::ChoisirEcran(n, i));
                        }
                        let f = self.sorties.get(&n).copied().unwrap_or_default();
                        ui.horizontal(|ui| {
                            let mut ouverte = f.ouverte;
                            if ui.checkbox(&mut ouverte, "Fenêtre de sortie").changed() {
                                actes_sortie.push(Act::BasculerSortie(n));
                            }
                            let mut plein = f.plein_ecran;
                            if ui.checkbox(&mut plein, "Plein écran").changed() {
                                actes_sortie.push(Act::PleinEcranSortie(n));
                            }
                        });
                        ui.add_space(4.0);
                        continue;
                    }
                    if noeud.kind == "texture.retroaction" && p.id == "cible" {
                        let liste: Vec<(NodeId, String)> = self
                            .projet
                            .history
                            .graph()
                            .nodes()
                            .filter(|x| x.id != n && !registry().get(&x.kind).is_some_and(|d| d.structurel))
                            .map(|x| (x.id, self.projet.history.graph().chemin(x.id).unwrap_or_else(|| x.nom.clone())))
                            .collect();
                        if let Some(nouveau) = selecteur_noeud(ui, p, &courant, &liste)
                            && let Err(e) = sync::regler(&mut self.projet.history, n, &p.id, nouveau, self.geste)
                        {
                            erreurs.push(e);
                        }
                        continue;
                    }
                    let liee = noeud.liaisons.contains_key(&p.id);
                let module = noeud.liaisons.get(&p.id).map(|l| liaison::source_canal(self.projet.history.graph(), l));
                    let nouveau = if noeud.kind == "audio.analyse" && p.id == "device" {
                        let actuel = match &courant {
                            ParamValue::Texte(t) => t.clone(),
                            _ => String::new(),
                        };
                        ui.label("Son à analyser");
                        let (choix, rect) = ui
                            .add_enabled_ui(!liee, |ui| choix_source_audio(ui, n, &actuel, fichier, &self.peripheriques_audio))
                            .inner;
                        self.rect_source_audio = self.essai.is_some().then_some(rect);
                        ui.add(egui::Label::new(egui::RichText::new(AIDE_SOURCE_AUDIO).small().color(theme::TEXTE_DOUX)).wrap());
                        if !fichier && let Some(niveau) = self.moteur.canaux(n).iter().find(|(c, _)| c == "niveau").map(|(_, v)| *v) {
                            crate::diagnostic_audio::vumetre(ui, ui.available_width(), niveau, 8.0);
                            if self.silences.alerte(n, Instant::now()) {
                                let message = crate::diagnostic_audio::message_alerte(&actuel);
                                diagnostic(ui, "Aucun son", &message, theme::AVERTISSEMENT, theme::AVERTISSEMENT);
                            }
                        }
                        ui.add_space(4.0);
                        match choix {
                            None => None,
                            Some(ChoixAudio::Fichier) => {
                                if !fichier && let Err(e) = sync::regler(&mut self.projet.history, n, "source", ParamValue::Int(crate::diagnostic_audio::SOURCE_FICHIER), self.geste) {
                                    erreurs.push(e);
                                }
                                None
                            }
                            Some(ChoixAudio::Peripherique(nom)) => {
                                if fichier && let Err(e) = sync::regler(&mut self.projet.history, n, "source", ParamValue::Int(crate::diagnostic_audio::SOURCE_PERIPHERIQUE), self.geste) {
                                    erreurs.push(e);
                                }
                                (nom != actuel).then(|| ParamValue::Texte(nom))
                            }
                        }
                    } else {
                        let mut demande = false;
                        let r = ui.add_enabled_ui(!liee, |ui| widget_param(ui, p, &courant, module.as_deref(), &mut demande)).inner;
                        if demande {
                            parcourir = Some(p.id.clone());
                        }
                        r
                    };
                    if let Some(mut nouveau) = nouveau {
                        // Un chemin de fichier sous le dossier du projet est gardé en relatif.
                        if p.id == "fichier"
                            && let ParamValue::Texte(t) = &mut nouveau
                            && let Some(d) = self.moteur.dossier_projet()
                        {
                            *t = projekt_engine::fichiers::relativiser(t, d);
                        }
                        if let Err(e) = sync::regler(&mut self.projet.history, n, &p.id, nouveau, self.geste) {
                            erreurs.push(e);
                        }
                    }
                    if liaison::est_liable(p)
                        && let Some(e) = liaison::ligne(ui, &mut self.projet.history, &self.moteur, n, p, self.geste)
                    {
                        erreurs.push(e);
                    }
                    if let Some(c) = parent {
                        match exposes.get(&p.id) {
                            Some(nom) => {
                                if ui.small_button(format!("Exposé sur le composant ({nom}) : masquer")).clicked() {
                                    expositions.push(Command::HideParam { composant: c, nom: nom.clone() });
                                }
                            }
                            None => {
                                if ui.small_button("Exposer sur le composant").clicked() {
                                    let nom = format!("{} {}", noeud.nom, p.libelle);
                                    expositions.push(Command::ExposeParam { composant: c, node: n, param: p.id.clone(), nom: Some(nom) });
                                }
                            }
                        }
                        ui.add_space(4.0);
                    }
                }
                    });
            }
        });
        if let Some(param) = parcourir {
            self.lancer_parcourir(n, &param, &noeud.kind);
        }
        for cmd in expositions {
            if let Err(e) = appliquer(&mut self.projet.history, cmd, None) {
                erreurs.push(e);
            }
        }
        for e in erreurs {
            self.signaler(e);
        }
        let ctx = ui.ctx().clone();
        for a in actes_sortie {
            self.executer(&ctx, a);
        }
    }

    /// Suit le silence de chaque nœud `audio.analyse` en source Périphérique (alerte du panneau et
    /// du nœud), sur le niveau capté avant gain. Appelé à chaque image, après l'évaluation.
    fn suivre_silences(&mut self, maintenant: Instant) {
        let g = self.projet.history.graph();
        let analyses: Vec<NodeId> = g.nodes().filter(|x| x.kind == "audio.analyse").map(|x| x.id).collect();
        for &n in &analyses {
            let fichier = crate::diagnostic_audio::mode_fichier(g.node(n).and_then(|x| x.params.get("source")));
            let niveau = if fichier { None } else { self.moteur.niveau_capte(n) };
            self.silences.suivre(n, niveau, maintenant);
        }
        self.silences.garder(&analyses);
    }

    /// Ouvre la boîte de dialogue de fichier (portail du système) dans un fil : l'interface ne se
    /// fige pas. Le résultat est repris par [`Self::recevoir_fichier_choisi`].
    fn lancer_parcourir(&mut self, n: NodeId, param: &str, kind: &str) {
        if self.parcourir.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let dossier = self.moteur.dossier_projet().map(Path::to_path_buf);
        let extensions = extensions_fichier(kind);
        let param = param.to_string();
        std::thread::spawn(move || {
            let mut d = rfd::FileDialog::new().set_title("Choisir un fichier");
            if let Some(dossier) = dossier {
                d = d.set_directory(dossier);
            }
            if !extensions.is_empty() {
                d = d.add_filter("Fichiers pris en charge", extensions);
            }
            d = d.add_filter("Tous les fichiers", &["*"]);
            let _ = tx.send((n, param, d.pick_file()));
        });
        self.parcourir = Some(rx);
    }

    /// Applique le fichier choisi dans la boîte « Parcourir… » (relatif au projet si possible).
    fn recevoir_fichier_choisi(&mut self) {
        let Some(rx) = &self.parcourir else { return };
        let (n, param, chemin) = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => (NodeId(0), String::new(), None),
        };
        self.parcourir = None;
        let Some(chemin) = chemin else { return };
        let mut texte = chemin.to_string_lossy().into_owned();
        if let Some(d) = self.moteur.dossier_projet() {
            texte = projekt_engine::fichiers::relativiser(&texte, d);
        }
        if let Err(e) = sync::regler(&mut self.projet.history, n, &param, ParamValue::Texte(texte), self.geste) {
            self.signaler(e);
        }
    }

    /// Sélection multiple : les paramètres communs (même identifiant et même type) sont
    /// modifiables ensemble ; une modification s'applique à tous les nœuds.
    fn panneau_multiple(&mut self, ui: &mut egui::Ui, ids: &[NodeId]) {
        ui.label(egui::RichText::new(format!("{} nœuds sélectionnés", ids.len())).strong());
        let g = self.projet.history.graph();
        let noeuds: Vec<projekt_graph::Node> = ids.iter().filter_map(|n| g.node(*n).cloned()).collect();
        let defs: Vec<&projekt_graph::NodeKindDef> = noeuds.iter().filter_map(|n| registry().get(&n.kind)).collect();
        if noeuds.len() < 2 || defs.len() != noeuds.len() {
            return;
        }
        let communs: Vec<&ParamDef> = defs[0]
            .parametres
            .iter()
            .filter(|p| p.id != "code" && !defs[0].structurel)
            .filter(|p| {
                defs.iter().all(|d| {
                    d.parametre(&p.id)
                        .is_some_and(|q| std::mem::discriminant(&q.defaut) == std::mem::discriminant(&p.defaut) && q.choix == p.choix)
                })
            })
            .collect();
        ui.separator();
        if communs.is_empty() {
            ui.label("Aucun paramètre commun à ces nœuds.");
            return;
        }
        let mut changements: Vec<(String, ParamValue)> = Vec::new();
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::CollapsingHeader::new(egui::RichText::new("Paramètres communs").strong()).id_salt("communs").default_open(true).show(ui, |ui| {
                for p in communs {
                    let valeur = |n: &projekt_graph::Node| n.params.get(&p.id).cloned().unwrap_or_else(|| p.defaut.clone());
                    let courant = valeur(&noeuds[0]);
                    let differents = noeuds.iter().any(|n| valeur(n) != courant);
                    let liee = noeuds.iter().any(|n| n.liaisons.contains_key(&p.id));
                    let mut ignore = false;
                    if let Some(v) = ui.add_enabled_ui(!liee, |ui| widget_param(ui, p, &courant, liee.then_some("canal"), &mut ignore)).inner {
                        changements.push((p.id.clone(), v));
                    }
                    if differents {
                        ui.weak("Valeurs différentes : une modification les aligne toutes.");
                    }
                }
            });
        });
        let mut erreurs = Vec::new();
        for (param, v) in changements {
            for n in ids {
                if let Err(e) = sync::regler(&mut self.projet.history, *n, &param, v.clone(), self.geste) {
                    erreurs.push(e);
                }
            }
        }
        for e in erreurs {
            self.signaler(e);
        }
    }

    /// Nom du nœud, modifiable (renommé à la perte du focus, une entrée d'historique).
    fn champ_nom(&mut self, ui: &mut egui::Ui, n: NodeId, actuel: &str) {
        let mut texte = match &self.renommage {
            Some((id, t)) if *id == n => t.clone(),
            _ => actuel.to_string(),
        };
        let r = ui.add(egui::TextEdit::singleline(&mut texte).font(egui::TextStyle::Heading).desired_width(f32::INFINITY));
        if r.changed() {
            self.renommage = Some((n, texte.clone()));
        }
        if r.lost_focus()
            && let Some((id, t)) = self.renommage.take()
            && id == n
            && t != actuel
            && let Err(e) = appliquer(&mut self.projet.history, Command::RenameNode { node: n, nom: t }, None)
        {
            self.signaler(e);
        }
    }

    /// Panneau d'un composant : actions, paramètres exposés (édités dans leurs nœuds), ports.
    fn panneau_composant(&mut self, ui: &mut egui::Ui, c: NodeId) {
        let mut actes = vec![];
        ui.horizontal_wrapped(|ui| {
            if ui.button("Entrer").clicked() {
                actes.push(Act::Niveau(Some(c)));
            }
            if ui.button("Dégrouper").clicked() {
                actes.push(Act::Degrouper);
            }
            if ui.button("Enregistrer dans la bibliothèque").clicked() {
                actes.push(Act::EnregistrerComposant(c));
            }
            if ui.button("Exporter…").clicked() {
                actes.push(Act::ExporterComposant(c));
            }
        });
        ui.separator();
        ui.label(egui::RichText::new("Paramètres exposés").strong());
        let exposes = self.projet.history.graph().parametres_exposes(c);
        if exposes.is_empty() {
            ui.weak("Aucun. Entrez dans le composant et cliquez sur « Exposer sur le composant » sous un paramètre.");
        }
        let mut erreurs = vec![];
        let mut masquer = vec![];
        egui::ScrollArea::vertical().id_salt("exposes").max_height(ui.available_height() - 120.0).show(ui, |ui| {
            for (nom, node, pd) in &exposes {
                let Some(interne) = self.projet.history.graph().node(*node) else { continue };
                let courant = interne.params.get(&pd.id).cloned().unwrap_or_else(|| pd.defaut.clone());
                let lie = interne.liaisons.contains_key(&pd.id);
                let mut affiche = pd.clone();
                affiche.libelle = nom.clone();
                ui.push_id((node.0, &pd.id), |ui| {
                    if let Some(v) = ui.add_enabled_ui(!lie, |ui| widget_param(ui, &affiche, &courant, lie.then_some("canal"), &mut false)).inner
                        && let Err(e) = sync::regler(&mut self.projet.history, *node, &pd.id, v, self.geste)
                    {
                        erreurs.push(e);
                    }
                    if ui.small_button("Masquer").clicked() {
                        masquer.push(nom.clone());
                    }
                });
                ui.add_space(4.0);
            }
        });
        for nom in masquer {
            if let Err(e) = appliquer(&mut self.projet.history, Command::HideParam { composant: c, nom }, None) {
                erreurs.push(e);
            }
        }
        ui.separator();
        let g = self.projet.history.graph();
        let ports = |v: Vec<projekt_graph::PortDef>| v.iter().map(|p| format!("{} ({:?})", p.nom, p.type_)).collect::<Vec<_>>().join(", ");
        ui.weak(format!("Entrées : {}", ports(g.entrees_de(c))));
        ui.weak(format!("Sorties : {}", ports(g.sorties_de(c))));
        for e in erreurs {
            self.signaler(e);
        }
        let ctx = ui.ctx().clone();
        for a in actes {
            if matches!(a, Act::Degrouper) {
                self.selection = vec![c];
                self.selection_manuelle = vec![c];
            }
            self.executer(&ctx, a);
        }
    }

    fn editeur_code(&mut self, ui: &mut egui::Ui, n: NodeId, maintenant: Instant, glsl: bool) {
        self.tampon_code.synchroniser(&mut self.projet.history, n, maintenant);
        if glsl {
            ui.label("Code GLSL 450 : vec4 image(vec2 uv, float t), p1 à p4, iTime, iResolution, iChannel0 et iChannel1");
        } else {
            ui.label("Code WGSL : fn image(uv: vec2<f32>, t: f32) -> vec4<f32>, paramètres p1 à p4, textures a et b");
        }
        let r = egui::ScrollArea::vertical()
            .id_salt("code")
            .max_height((ui.available_height() - 140.0).max(160.0))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.tampon_code.texte)
                        .font(egui::TextStyle::Monospace)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(18)
                        .lock_focus(true),
                )
            });
        if r.inner.changed() {
            self.tampon_code.modifie(maintenant);
        }
        if self.tampon_code.en_attente() {
            ui.weak("Compilation en attente…");
        }
        match self.moteur.erreur(n) {
            Some(e) => {
                ui.colored_label(Color32::from_rgb(255, 130, 130), "Erreur de compilation");
                egui::ScrollArea::vertical().id_salt("erreur").max_height(120.0).show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(e).monospace().color(Color32::from_rgb(255, 150, 150))).wrap());
                });
            }
            None => {
                ui.colored_label(Color32::from_rgb(120, 200, 140), "Compilé");
            }
        }
    }

    fn fenetre_dialogue(&mut self, ctx: &egui::Context) {
        let mut valider = false;
        let mut annuler = false;
        if let Some(d) = &mut self.dialogue {
            egui::Window::new(if d.ouvrir { "Ouvrir un projet" } else { "Enregistrer le projet sous" })
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("Chemin du fichier *.projekt");
                    let r = ui.add(egui::TextEdit::singleline(&mut d.chemin).desired_width(480.0));
                    r.request_focus();
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        valider = true;
                    }
                    ui.horizontal(|ui| {
                        if ui.button(if d.ouvrir { "Ouvrir" } else { "Enregistrer" }).clicked() {
                            valider = true;
                        }
                        if ui.button("Annuler").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            annuler = true;
                        }
                    });
                });
        }
        if valider {
            self.valider_dialogue();
        } else if annuler && self.dialogue.take().is_some_and(|d| d.puis.is_some()) {
            self.signaler("Enregistrement annulé : le projet n'a pas été remplacé");
        }
    }

    /// Recherche de nœud ouverte par Tab, à la position du pointeur.
    fn recherche_tab(&mut self, ctx: &egui::Context) {
        let mut ajout: Option<(String, Pos2)> = None;
        let mut fermer = false;
        if let Some((pos, texte)) = &mut self.recherche_tab {
            let dans_composant = self.miroir.niveau().is_some();
            let r = egui::Area::new(egui::Id::unique("recherche-tab")).order(egui::Order::Foreground).fixed_pos(*pos).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| menu_recherche(ui, texte, dans_composant))
            });
            if let Some(kind) = r.inner.inner {
                let g = self.transform.inverse() * *pos;
                ajout = Some((kind, g));
            }
            if ctx.input(|i| i.key_pressed(Key::Escape)) || (r.response.clicked_elsewhere()) {
                fermer = true;
            }
        }
        if let Some((kind, pos)) = ajout {
            // Déposé sur un lien : le nœud s'y insère (en un seul pas), sinon simple ajout.
            let g = self.projet.history.graph();
            let niveau = self.niveau();
            let insertion = recherche::lien_sous_point_dans(g, [pos.x, pos.y], 15.0, niveau)
                .and_then(|l| recherche::commande_inserer_sur_lien(g, &kind, [pos.x, pos.y], &l));
            let fait = match insertion {
                Some((cmd, _)) => appliquer(&mut self.projet.history, cmd, None),
                None => Err(String::new()),
            };
            if fait.is_err() {
                let ajout = g_ajout(self.projet.history.graph(), &kind, [pos.x, pos.y], niveau)
                    .and_then(|cmd| appliquer(&mut self.projet.history, cmd, None));
                if let Err(e) = ajout {
                    self.signaler(e);
                }
            }
            fermer = true;
        }
        if fermer {
            self.recherche_tab = None;
        }
    }

    /// Fenêtre d'export ou d'import d'un composant (chemin d'un fichier *.projekt-comp).
    fn fenetre_composant(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.dialogue_composant else { return };
        let (mut valider, mut annuler) = (false, false);
        let titre = if d.exporter.is_some() { "Exporter le composant" } else { "Importer un composant" };
        egui::Window::new(titre).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label("Chemin du fichier *.projekt-comp");
            let r = ui.add(egui::TextEdit::singleline(&mut d.chemin).desired_width(480.0));
            r.request_focus();
            valider = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.horizontal(|ui| {
                valider |= ui.button(if d.exporter.is_some() { "Exporter" } else { "Importer" }).clicked();
                annuler = ui.button("Annuler").clicked() || ui.input(|i| i.key_pressed(Key::Escape));
            });
        });
        if annuler {
            self.dialogue_composant = None;
        } else if valider {
            let d = self.dialogue_composant.take().expect("dialogue ouvert");
            let chemin = PathBuf::from(d.chemin.trim());
            match d.exporter {
                Some(c) => match bibliotheque::exporter(self.projet.history.graph(), c, &chemin) {
                    Ok(p) => self.signaler(format!("Composant exporté : {}", p.display())),
                    Err(e) => self.signaler(e),
                },
                None => self.importer(&chemin),
            }
        }
    }

    /// Une fenêtre par nœud de sortie ouvert, chacune en plein écran sur l'écran choisi
    /// par son paramètre `ecran` (indice de `available_monitors()` de winit).
    fn afficher_sorties(&mut self, ctx: &egui::Context) {
        let noir = self.pilotage.noir;
        let noeuds = self.noeuds_sortie();
        self.sorties.retain(|n, _| noeuds.contains(n));
        for n in noeuds {
            let Some(f) = self.sorties.get(&n).copied().filter(|f| f.ouverte) else { continue };
            let tex = self.apercus.id(n);
            let (l, h) = self.moteur.taille(n).unwrap_or(self.moteur.resolution());
            let ratio = l as f32 / h as f32;
            let titre = format!("Projekt - Sortie : {}", self.projet.history.graph().chemin(n).unwrap_or_default());
            let mut builder = ViewportBuilder::default().with_title(titre).with_inner_size([960.0, 540.0]).with_fullscreen(f.plein_ecran);
            if f.plein_ecran {
                // Un changement d'écran devient un `SetMonitor` (egui compare les builders).
                builder.monitor = self.ecran_de(n);
            }
            let (mut fermer, mut basculer, mut quitter) = (false, false, false);
            ctx.show_viewport_immediate(ViewportId::from_hash_of(("projekt-sortie", n.0)), builder, |ui, _classe| {
                ui.ctx().input(|i| {
                    fermer |= i.viewport().close_requested();
                    basculer |= i.key_pressed(Key::F11);
                    quitter |= f.plein_ecran && i.key_pressed(Key::Escape);
                });
                egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::BLACK)).show(ui, |ui| {
                    let zone = ui.max_rect();
                    ui.painter().rect_filled(zone, 0.0, Color32::BLACK);
                    if let Some(t) = tex {
                        let r = ajuster(zone, ratio);
                        ui.painter().image(t, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    // Fondu au noir du Master : un voile noir opaque par-dessus l'image.
                    if noir > 0.0 {
                        ui.painter().rect_filled(zone, 0.0, Color32::from_black_alpha((noir * 255.0).round() as u8));
                    }
                });
            });
            let f = self.sorties.entry(n).or_default();
            if fermer {
                *f = FenetreSortie::default();
            } else if basculer {
                f.plein_ecran = !f.plein_ecran;
            } else if quitter {
                f.plein_ecran = false;
            }
        }
    }
}

/// Commande d'ajout d'un nœud dans le composant `niveau` (racine si `None`).
fn g_ajout(g: &projekt_graph::Graph, kind: &str, position: [f32; 2], niveau: Option<NodeId>) -> Result<Command, String> {
    g.commande_ajouter(kind, position, niveau).map_err(|e| e.to_string())
}

/// Liste des écrans (0 : celui de la fenêtre) ; renvoie la valeur du paramètre `ecran` choisie.
/// Lignes de l'arborescence sous `parent` : un composant est un en-tête repliable (ouvert s'il
/// contient le niveau affiché), un nœud simple une ligne sélectionnable.
#[allow(clippy::too_many_arguments)]
fn ligne_arbre(
    ui: &mut egui::Ui,
    g: &Graph,
    parent: Option<NodeId>,
    courant: Option<NodeId>,
    selection: &[NodeId],
    profondeur: usize,
    aller: &mut Option<NodeId>,
    lignes: &mut Vec<(NodeId, String, Rect)>,
    essai: bool,
) {
    let mut enfants: Vec<&projekt_graph::Node> = g.enfants(parent).filter(|n| !projekt_graph::composant::est_kind_port(&n.kind)).collect();
    enfants.sort_by(|a, b| (!g.est_composant(a.id), a.nom.to_lowercase()).cmp(&(!g.est_composant(b.id), b.nom.to_lowercase())));
    for n in enfants {
        if g.est_composant(n.id) {
            let ouvert_ici = courant == Some(n.id);
            let contient = g.ancetres(courant).contains(&n.id);
            let id = ui.make_persistent_id(("arbre", n.id.0));
            let mut etat = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, contient || ouvert_ici);
            let r = ui.horizontal(|ui| {
                etat.show_toggle_button(ui, egui::collapsing_header::paint_default_icon);
                theme::icone_composant(ui, if ouvert_ici { theme::ACCENT } else { theme::TEXTE_DOUX });
                let texte = if ouvert_ici { egui::RichText::new(&n.nom).strong().color(theme::ACCENT) } else { egui::RichText::new(&n.nom) };
                ui.selectable_label(ouvert_ici, texte).on_hover_text("Entrer dans le composant")
            });
            if essai {
                lignes.push((n.id, n.nom.clone(), r.inner.rect));
            }
            if r.inner.clicked() {
                *aller = Some(n.id);
            }
            etat.show_body_indented(&r.response, ui, |ui| {
                ligne_arbre(ui, g, Some(n.id), courant, selection, profondeur + 1, aller, lignes, essai);
            });
        } else {
            let r = ui.horizontal(|ui| {
                ui.add_space(ui.spacing().indent);
                ui.selectable_label(selection.contains(&n.id), &n.nom).on_hover_text(g.chemin(n.id).unwrap_or_default())
            });
            if essai {
                lignes.push((n.id, n.nom.clone(), r.inner.rect));
            }
            if r.inner.clicked() {
                *aller = Some(n.id);
            }
        }
    }
}

fn choix_ecran(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, ecrans: &[Ecran], actuel: Option<usize>) -> Option<i32> {
    let texte = |e: Option<usize>| match e.and_then(|i| ecrans.get(i)) {
        Some(x) => x.libelle(),
        None => "Écran de la fenêtre".to_string(),
    };
    let mut choisi = actuel;
    egui::ComboBox::from_id_salt(id).selected_text(texte(actuel)).show_ui(ui, |ui| {
        ui.selectable_value(&mut choisi, None, texte(None));
        for i in 0..ecrans.len() {
            ui.selectable_value(&mut choisi, Some(i), texte(Some(i)));
        }
    });
    (choisi != actuel).then(|| choisi.map_or(0, |i| i as i32 + 1))
}

impl eframe::App for App {
    /// Appelée avant chaque image, et aussi quand la fenêtre est réduite ou cachée (eframe ne
    /// peint alors pas, mais appelle `logic` à la demande). Les requêtes du serveur MCP y sont
    /// traitées : un outil répond donc même fenêtre réduite. Le serveur réveille la boucle à
    /// chaque requête (voir `mcp::lancer_avec_reveil`).
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let temps = self.reglages.horloge.temps(Instant::now());
        if self.traiter_mcp(temps) > 0 {
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let maintenant = Instant::now();
        // Limite de cadence changée dans la barre d'outils : présentation de la surface et mémoire.
        if self.limite_cadence != self.limite_surface {
            frame.set_wgpu_surface_config(self.limite_cadence.surface());
            self.limite_surface = self.limite_cadence;
            if let Err(e) = self.config.memoriser_limite_cadence(self.limite_cadence) {
                self.signaler(e);
            }
        }
        // Zoom plus doux qu'egui par défaut (1/200) : un cran de molette vaut environ x1,5.
        if ctx.options(|o| o.input_options.scroll_zoom_speed) != vue::VITESSE_MOLETTE {
            ctx.options_mut(|o| o.input_options.scroll_zoom_speed = vue::VITESSE_MOLETTE);
        }

        // Un geste (curseur, glisser) dure tant que le bouton de la souris reste enfoncé.
        if !ctx.input(|i| i.pointer.any_down()) {
            self.geste += 1;
        }
        let dt = ctx.input(|i| i.unstable_dt).max(1e-4);
        self.fps += (1.0 / dt - self.fps) * 0.1;

        // Raccourcis clavier.
        let mut actes = self.raccourcis(&ctx);
        if !ctx.egui_wants_keyboard_input() {
            let (suppr, tab) = ctx.input_mut(|i| {
                let s = i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace);
                let sur_editeur = i.pointer.hover_pos().is_some_and(|p| self.rect_editeur.contains(p));
                let t = sur_editeur && self.onglet == Onglet::Editeur && i.consume_key(Modifiers::NONE, Key::Tab);
                (s, t.then(|| i.pointer.hover_pos()).flatten())
            });
            // Retour arrière : supprime la sélection, ou sort du composant s'il n'y en a pas.
            let retour = ctx.input(|i| i.key_pressed(Key::Backspace));
            if suppr && self.onglet == Onglet::Editeur {
                if retour && self.noeuds_selectionnes().is_empty() && self.niveau().is_some() {
                    self.remonter();
                } else {
                    self.supprimer_selection();
                }
            }
            if self.onglet == Onglet::Editeur {
                let (degrouper, grouper) = ctx.input_mut(|i| {
                    let d = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::G);
                    (d, !d && i.consume_key(Modifiers::COMMAND, Key::G))
                });
                if degrouper {
                    actes.push(Act::Degrouper);
                }
                if grouper {
                    actes.push(Act::Grouper);
                }
                let (copier, couper, colle, dupliquer, tout, cadrer, accueil, echap, ranger) = ctx.input_mut(|i| {
                    let colle = i.events.iter().find_map(|e| if let egui::Event::Paste(t) = e { Some(t.clone()) } else { None });
                    (
                        i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
                        i.events.iter().any(|e| matches!(e, egui::Event::Cut)),
                        colle,
                        i.consume_key(Modifiers::COMMAND, Key::D),
                        i.consume_key(Modifiers::COMMAND, Key::A),
                        i.consume_key(Modifiers::NONE, Key::F),
                        i.consume_key(Modifiers::NONE, Key::Home),
                        i.key_pressed(Key::Escape),
                        i.consume_key(Modifiers::COMMAND, Key::R),
                    )
                });
                if ranger && !ctx.egui_wants_keyboard_input() {
                    actes.push(Act::Ranger);
                }
                if copier {
                    actes.push(Act::Copier);
                }
                if couper {
                    actes.push(Act::Couper);
                }
                if let Some(t) = colle {
                    self.coller(&ctx, &t);
                }
                if dupliquer {
                    actes.push(Act::Dupliquer);
                }
                if tout {
                    actes.push(Act::ToutSelectionner);
                }
                if cadrer {
                    actes.push(Act::Cadrer);
                }
                if accueil {
                    actes.push(Act::Tout);
                }
                if echap && self.recherche_tab.is_none() {
                    self.selection_manuelle.clear();
                    let fenetre = self.aide || self.dialogue.is_some() || self.confirmation.is_some() || self.dialogue_composant.is_some();
                    if !fenetre && self.niveau().is_some() {
                        self.remonter();
                    }
                }
            }
            if let Some(p) = tab {
                self.recherche_tab = Some((p, Recherche::default()));
            }
        }

        // Commandes du Master, scène lue en tâche de fond, puis état Ableton pour ce tour.
        // Un seul instant par image : une lecture MCP évalue au même temps, donc ne fait pas
        // avancer les nœuds temporels (rétroaction) au-delà de l'image.
        let temps = self.reglages.horloge.temps(maintenant);
        self.synchroniser_ableton();
        self.recevoir_scene();

        // Code en attente d'envoi, puis graphe vers éditeur, évaluation et aperçus.
        self.envoyer_code(false);
        if let Some(reste) = self.tampon_code.reste(maintenant) {
            ctx.request_repaint_after(reste);
        }
        self.miroir.reconcilier(self.projet.history.graph());
        // Vraie borne de cadence : tant que la période n'est pas écoulée depuis la dernière
        // évaluation, l'interface se redessine (événements d'entrée compris) mais le graphe n'est
        // pas réévalué, la sortie garde sa dernière image.
        let evaluer = self.limite_cadence.doit_evaluer(maintenant, self.derniere_evaluation);
        let debut_image = maintenant;
        let mut evalues = 0;
        let mut ms_evaluation = 0.0;
        if evaluer {
        self.derniere_evaluation = maintenant;
        if self.profil.as_ref().is_some_and(|p| p.gpu) {
            // Mesure : le travail GPU de l'image précédente est terminé avant de chronométrer.
            let _ = self.rs.device.poll(wgpu::PollType::wait_indefinitely());
        }
        let t0 = Instant::now();
        self.moteur.set_dossier_projet(self.projet.chemin.as_deref().and_then(std::path::Path::parent));
        let ids: Vec<NodeId> = self.projet.history.graph().nodes().map(|n| n.id).collect();
        // Ce qui est calculé à cette image (voir `modes_apercu::besoins`) : les sorties projecteur
        // (avec leurs dépendances, que le moteur ajoute), la visionneuse et les aperçus animés par
        // le mode, à cadence limitée. `PROJEKT_APERCUS=tout` garde l'ancien comportement.
        let ancien = self.apercus_tout;
        self.survol = self.noeud_survole(&ctx);
        let sorties = self.noeuds_sortie();
        let visibles = if ancien { Vec::new() } else { self.noeuds_a_apercevoir() };
        let sans_image: Vec<NodeId> = if ancien { Vec::new() } else { visibles.iter().copied().filter(|n| self.attend_image(*n)).collect() };
        let survol = self.survol.filter(|n| self.projet.history.graph().node(*n).is_some());
        let besoins = modes_apercu::besoins(&Situation {
            mode: if ancien { ModeApercu::Tous } else { self.reglages.mode },
            tous: &ids,
            sorties: &sorties,
            visibles: &visibles,
            sans_image: &sans_image,
            selection: &self.selection,
            survol,
            epingles: &self.epingles,
        });
        let revision = self.projet.history.graph().revision();
        let px = vue::MINIATURE.x * self.transform.scaling * ctx.pixels_per_point();
        let largeur = (px.max(1.0).ceil() as u32).next_power_of_two();
        let apercus_dus = maintenant.duration_since(self.apercus_maj) >= PERIODE_APERCUS
            || revision != self.apercus_revision
            || largeur != self.apercus_largeur
            || visibles != self.apercus_noeuds
            || besoins.animes != self.apercus_animes;
        // Une seule évaluation par image : les aperçus animés s'y ajoutent à cadence limitée.
        let mut a_evaluer: Vec<NodeId> = besoins.continu.iter().copied().collect();
        if apercus_dus {
            a_evaluer.extend(besoins.animes.iter().copied());
        }
        match self.moteur.evaluate(self.projet.history.graph(), temps, &a_evaluer) {
            Ok(r) => evalues += r.recalcules.len(),
            Err(e) => self.signaler(e.to_string()),
        }
        if apercus_dus {
            if !ancien {
                // Changement de graphe ou de taille : toutes les miniatures visibles sont refaites ;
                // sinon seules les animées (les autres gardent leur dernière image).
                let complet = revision != self.apercus_revision || largeur != self.apercus_largeur;
                let rafraichir: Vec<NodeId> = if complet { visibles.clone() } else { besoins.animes.iter().copied().collect() };
                self.apercus.reduire(&mut self.moteur, &self.rs, &visibles, &rafraichir, px);
            }
            self.apercus_maj = maintenant;
            self.apercus_revision = revision;
            self.apercus_largeur = largeur;
            self.apercus_noeuds = visibles;
            self.apercus_animes = besoins.animes;
        }
        if self.profil.as_ref().is_some_and(|p| p.gpu) {
            // Mesure : on attend la fin du travail GPU pour compter son coût dans l'évaluation.
            let _ = self.rs.device.poll(wgpu::PollType::wait_indefinitely());
        }
        for &n in &ids {
            self.courbes.enregistrer(n, temps, self.moteur.canaux(n));
        }
        self.suivre_silences(Instant::now());
        self.courbes.garder(|n| self.projet.history.graph().node(n).is_some());
        self.temps_rendu_ms += (t0.elapsed().as_secs_f32() * 1000.0 - self.temps_rendu_ms) * 0.1;
        ms_evaluation = t0.elapsed().as_secs_f64() * 1000.0;
        }
        let t1 = Instant::now();
        // Nouveaux nœuds du moteur (sorties) : leurs textures sont enregistrées sans attendre.
        self.apercus.mettre_a_jour(&self.moteur, self.projet.history.graph(), &self.rs);
        let ms_apercus = t1.elapsed().as_secs_f64() * 1000.0;
        self.ms_editeur = 0.0;

        // Interface.
        egui::Panel::top("menu").show(ui, |ui| actes.extend(self.menu(ui)));
        self.sonder_mise_a_jour(&ctx);
        if self.maj.banniere || self.maj.en_installation() {
            egui::Panel::top("maj").show(ui, |ui| self.bandeau_mise_a_jour(ui));
        }
        egui::Panel::top("outils").show(ui, |ui| actes.extend(self.barre_outils(ui)));
        egui::Panel::bottom("etat").show(ui, |ui| self.barre_etat(ui));
        if self.mep.gauche_ouvert {
            let r = egui::Panel::left("arborescence")
                .default_size(self.mep.gauche)
                .size_range(crate::mise_en_page::LARGEUR_MIN..=crate::mise_en_page::LARGEUR_MAX)
                .show(ui, |ui| actes.extend(self.panneau_gauche(ui)));
            self.mep.gauche = r.response.rect.width();
        }
        let r = egui::Panel::right("parametres")
            .default_size(self.mep.droite)
            .size_range(crate::mise_en_page::LARGEUR_MIN..=crate::mise_en_page::LARGEUR_MAX)
            .show(ui, |ui| self.panneau_parametres(ui));
        self.mep.droite = r.response.rect.width();
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.onglet, Onglet::Editeur, "Éditeur")
                    .on_hover_text("Éditeur de nœuds");
                ui.selectable_value(&mut self.onglet, Onglet::Visionneuse, "Visionneuse")
                    .on_hover_text("Affiche la texture du nœud sélectionné en grand");
                ui.weak("Tab : ajouter un nœud  |  Ctrl+B : bibliothèque  |  F1 : raccourcis");
            });
            match self.onglet {
                Onglet::Editeur => {
                    let t = Instant::now();
                    self.editeur(ui);
                    self.ms_editeur = t.elapsed().as_secs_f64() * 1000.0;
                }
                Onglet::Visionneuse => self.visionneuse(ui),
            }
        });
        if self.onglet == Onglet::Editeur {
            let niveau = self.niveau();
            let erreurs =
                commentaires::afficher(&ctx, self.rect_editeur, self.transform, &mut self.projet.history, &mut self.commentaires, self.geste, niveau);
            for e in erreurs {
                self.signaler(e);
            }
        }
        for e in commentaires::fenetre_edition(&ctx, &mut self.projet.history, &mut self.commentaires) {
            self.signaler(e);
        }
        self.fenetre_aide(&ctx);
        self.etat_vide(&ctx);
        self.menu_fil(&ctx);
        self.gerer_depots(&ctx);
        if let Some(essai) = self.essai.as_ref() {
            let deposes = essai.depot_demande();
            if !deposes.is_empty() {
                let origine = self.point_depot(&ctx);
                self.deposer_fichiers(deposes, origine);
            }
        }
        self.memoriser_mise_en_page(&ctx);
        self.afficher_fenetre_ableton(&ctx);
        self.afficher_fenetre_performance(&ctx);
        self.recherche_tab(&ctx);
        self.fenetre_dialogue(&ctx);
        self.fenetre_confirmation(&ctx);
        self.fenetre_notes_mise_a_jour(&ctx);
        self.fenetre_confirmation_mise_a_jour(&ctx);
        for a in actes {
            self.executer(&ctx, a);
        }
        self.bouton_remonter(&ctx);
        self.recevoir_fichier_choisi();
        self.fenetre_composant(&ctx);
        self.afficher_sorties(&ctx);
        self.toasts.afficher(&ctx);

        // Enregistrement automatique.
        if self.principal().a_sauvegarder_auto() && self.derniere_sauvegarde.elapsed() > AUTOSAVE {
            self.derniere_sauvegarde = Instant::now();
            if let Err(e) = self.sauvegarder_auto() {
                self.signaler(e);
            }
        }

        if let Some(p) = self.profil.as_mut() {
            p.image([ms_evaluation, ms_apercus, self.ms_editeur, debut_image.elapsed().as_secs_f64() * 1000.0], evalues);
        }
        // Le rendu continue à la cadence choisie, même quand l'éditeur ne bouge pas. La limite
        // compte depuis le début de l'image : une image à 60 i/s dure 1/60 s au total.
        match self.limite_cadence.periode() {
            Some(periode) => ctx.request_repaint_after(periode.saturating_sub(self.derniere_evaluation.elapsed())),
            None => ctx.request_repaint(),
        }
    }

    fn on_exit(&mut self) {
        self.envoyer_code(true);
        let _ = self.sauvegarder_auto();
    }
}

/// Rectangle de rapport `ratio` centré dans `zone` (bandes noires, sans déformation).
/// Nœuds dont un aperçu est visible : la sélection (sans les identifiants inconnus), puis, si
/// l'éditeur est affiché, les nœuds du niveau `niveau` qui touchent `vue` (`None` : tous), avec
/// l'aperçu de la sortie de chaque composant visible. Sans doublon, par identifiant.
pub fn choisir_apercus(
    g: &Graph,
    niveau: Option<NodeId>,
    selection: &[NodeId],
    editeur_affiche: bool,
    vue: Option<Rect>,
) -> Vec<NodeId> {
    let mut v: Vec<NodeId> = selection.iter().copied().filter(|n| g.node(*n).is_some()).collect();
    if editeur_affiche {
        for n in g.enfants(niveau) {
            let rect = Rect::from_min_size(pos2(n.position[0], n.position[1]), vec2(sync::TAILLE_NOEUD[0] + 80.0, sync::TAILLE_NOEUD[1] + 160.0));
            if vue.is_none_or(|z| z.intersects(rect)) {
                v.push(n.id);
                if g.est_composant(n.id)
                    && let Some(s) = vue::apercu_de_composant(g, n.id)
                {
                    v.push(s);
                }
            }
        }
    }
    v.sort_unstable();
    v.dedup();
    v
}

/// Cible de « Remonter » depuis le niveau `niveau` : le niveau parent du composant ouvert, et ce
/// composant, à sélectionner en quittant. `None` à la racine (rien à remonter).
pub fn cible_remonter(g: &Graph, niveau: Option<NodeId>) -> Option<(Option<NodeId>, NodeId)> {
    let c = niveau?;
    Some((g.parent_de(c), c))
}

/// Cible de « Aller au nœud `n` » depuis le niveau `niveau` : le niveau qui contient `n`, et s'il
/// faut changer de niveau (sinon on cadre seulement). `None` si `n` n'existe pas.
pub fn cible_aller_au_noeud(g: &Graph, niveau: Option<NodeId>, n: NodeId) -> Option<(Option<NodeId>, bool)> {
    let parent = g.node(n)?.parent;
    Some((parent, parent != niveau))
}

pub fn ajuster(zone: Rect, ratio: f32) -> Rect {
    if zone.width() <= 0.0 || zone.height() <= 0.0 || ratio <= 0.0 {
        return zone;
    }
    let taille = if zone.width() / zone.height() > ratio {
        vec2(zone.height() * ratio, zone.height())
    } else {
        vec2(zone.width(), zone.width() / ratio)
    };
    Rect::from_center_size(zone.center(), taille)
}

fn menu_recherche(ui: &mut egui::Ui, texte: &mut Recherche, dans_composant: bool) -> Option<String> {
    ui.label("Ajouter un nœud");
    vue::menu_ajout(ui, texte, true, dans_composant)
}

/// Liste déroulante de nœuds pour un paramètre `Int` qui désigne un nœud (0 = aucun).
fn selecteur_noeud(ui: &mut egui::Ui, p: &ParamDef, courant: &ParamValue, noeuds: &[(NodeId, String)]) -> Option<ParamValue> {
    let actuel = match courant {
        ParamValue::Int(v) => *v,
        _ => 0,
    };
    let nom = |v: i32| match noeuds.iter().find(|(id, _)| id.0 as i64 == v as i64) {
        _ if v == 0 => "Aucun (sa propre entrée)".to_string(),
        Some((id, nom)) => format!("{nom} (#{})", id.0),
        None => format!("#{v} (introuvable)"),
    };
    ui.label(&p.libelle);
    let mut x = actuel;
    egui::ComboBox::from_id_salt(("noeud", &p.id)).selected_text(nom(actuel)).width(ui.available_width() - 70.0).show_ui(ui, |ui| {
        ui.selectable_value(&mut x, 0, nom(0));
        for (id, n) in noeuds {
            ui.selectable_value(&mut x, id.0 as i32, format!("{n} (#{})", id.0));
        }
    });
    ui.add_space(4.0);
    (x != actuel).then_some(ParamValue::Int(x))
}

/// Groupes repliables du panneau de paramètres, dans l'ordre d'affichage.
const GROUPES: [&str; 3] = ["Paramètres", "Résolution", "Code"];

/// Groupe d'un paramètre : la résolution et le code (shader) ont le leur.
fn groupe_de(kind: &str, p: &ParamDef) -> &'static str {
    if p.id == resolution::PARAM_RESOLUTION || p.id == resolution::PARAM_LARGEUR || p.id == resolution::PARAM_HAUTEUR {
        "Résolution"
    } else if p.id == "code" && matches!(kind, "texture.shader" | "texture.glsl") {
        "Code"
    } else {
        "Paramètres"
    }
}

/// Encadré d'erreur ou d'avertissement du panneau : titre coloré et message à la ligne.
fn diagnostic(ui: &mut egui::Ui, titre: &str, message: &str, couleur: Color32, texte: Color32) {
    egui::Frame::new()
        .fill(couleur.gamma_multiply(0.16))
        .stroke(egui::Stroke::new(1.0, couleur.gamma_multiply(0.8)))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(titre).strong().color(texte));
            ui.add(egui::Label::new(egui::RichText::new(message).monospace().color(texte)).wrap());
        });
}

/// Libellé d'un paramètre. S'il est modulé (lié à un canal), l'icône de modulation et la source
/// sont affichées sur la même ligne, en vert.
fn libelle_param(ui: &mut egui::Ui, libelle: &str, module: Option<&str>) {
    match module {
        Some(source) => {
            ui.horizontal(|ui| {
                theme::icone_modulation(ui, theme::MODULATION);
                ui.label(egui::RichText::new(libelle).color(theme::MODULATION).strong());
                ui.label(egui::RichText::new(format!("<- {source}")).small().color(theme::MODULATION));
            });
        }
        None => {
            ui.label(egui::RichText::new(libelle).color(theme::TEXTE));
        }
    }
}

/// Champs numériques de même largeur sur toute la ligne (Vec2, Vec3).
fn champs_numeriques(ui: &mut egui::Ui, valeurs: &mut [f32]) -> bool {
    let n = valeurs.len() as f32;
    let largeur = ((ui.available_width() - ui.spacing().item_spacing.x * (n - 1.0)) / n).max(40.0);
    ui.horizontal(|ui| {
        valeurs
            .iter_mut()
            .map(|c| ui.add_sized([largeur, ui.spacing().interact_size.y], egui::DragValue::new(c).speed(0.01)).changed())
            .fold(false, |a, b| a | b)
    })
    .inner
}

/// Le paramètre est un chemin de fichier (bouton « Parcourir… »).
fn est_chemin(p: &ParamDef) -> bool {
    p.id == "fichier"
}

/// Extensions proposées par la boîte « Parcourir… » selon le type du nœud.
fn extensions_fichier(kind: &str) -> &'static [&'static str] {
    match kind {
        "texture.image" => &["png", "jpg", "jpeg", "webp"],
        "texture.video" => &["mp4", "mov", "mkv", "webm", "avi", "m4v"],
        "audio.lecteur" => &["mp3", "wav", "flac", "ogg", "m4a", "aac"],
        "audio.analyse" => &["mp3", "wav", "flac", "ogg"],
        "geometrie.import_gltf" => &["gltf", "glb"],
        _ => &[],
    }
}

/// Contrôle d'un paramètre (libellé au-dessus, curseur ou champ sur toute la largeur du panneau).
/// `module` : source du canal si le paramètre est modulé.
/// `parcourir` passe à vrai si l'utilisateur demande la boîte de dialogue « Parcourir… » (chemins).
fn widget_param(ui: &mut egui::Ui, p: &ParamDef, courant: &ParamValue, module: Option<&str>, parcourir: &mut bool) -> Option<ParamValue> {
    let suffixe = p.unite.as_ref().map(|u| format!(" {u}")).unwrap_or_default();
    let plage = p.min.zip(p.max);
    if !matches!(courant, ParamValue::Bool(_)) {
        libelle_param(ui, &p.libelle, module);
    }
    // Curseur large : la place restante moins le champ de valeur.
    // La réserve suit la longueur du suffixe (« bpm », « s ») : un champ plus large que prévu
    // ferait grandir le panneau à chaque image.
    let largeur = (ui.available_width() - 90.0 - 7.0 * suffixe.chars().count() as f32).max(80.0);
    let resultat = match courant {
        ParamValue::Float(v) => {
            let mut x = *v;
            let r = match plage {
                Some((a, b)) => {
                    ui.spacing_mut().slider_width = largeur;
                    ui.add(egui::Slider::new(&mut x, a..=b).suffix(suffixe))
                }
                None => ui.add_sized([ui.available_width(), ui.spacing().interact_size.y], egui::DragValue::new(&mut x).speed(0.01).suffix(suffixe)),
            };
            r.changed().then_some(ParamValue::Float(x))
        }
        ParamValue::Int(v) if !p.choix.is_empty() => {
            let mut x = *v;
            let texte = |i: i32| p.choix.get(i as usize).cloned().unwrap_or_else(|| i.to_string());
            let mut change = false;
            egui::ComboBox::from_id_salt(("choix", &p.id)).selected_text(texte(x)).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
                for (i, libelle) in p.choix.iter().enumerate() {
                    change |= ui.selectable_value(&mut x, i as i32, libelle).changed();
                }
            });
            change.then_some(ParamValue::Int(x))
        }
        ParamValue::Int(v) => {
            let mut x = *v;
            let r = match plage {
                Some((a, b)) => {
                    ui.spacing_mut().slider_width = largeur;
                    ui.add(egui::Slider::new(&mut x, a as i32..=b as i32).suffix(suffixe))
                }
                None => ui.add_sized([ui.available_width(), ui.spacing().interact_size.y], egui::DragValue::new(&mut x).suffix(suffixe)),
            };
            r.changed().then_some(ParamValue::Int(x))
        }
        ParamValue::Bool(v) => {
            let mut x = *v;
            let texte = match module {
                Some(source) => format!("{}  (<- {source})", p.libelle),
                None => p.libelle.clone(),
            };
            ui.checkbox(&mut x, texte).changed().then_some(ParamValue::Bool(x))
        }
        ParamValue::Vec2(v) => {
            let mut x = *v;
            champs_numeriques(ui, &mut x).then_some(ParamValue::Vec2(x))
        }
        ParamValue::Vec3(v) => {
            let mut x = *v;
            champs_numeriques(ui, &mut x).then_some(ParamValue::Vec3(x))
        }
        ParamValue::Couleur(v) => {
            let mut x = *v;
            ui.color_edit_button_rgba_unmultiplied(&mut x).changed().then_some(ParamValue::Couleur(x))
        }
        ParamValue::Texte(t) => {
            let mut x = t.clone();
            if est_chemin(p) {
                // Chemin de fichier : champ et bouton « Parcourir… » côte à côte.
                let change = ui
                    .horizontal(|ui| {
                        let largeur = (ui.available_width() - 104.0).max(60.0);
                        let r = ui.add(egui::TextEdit::singleline(&mut x).desired_width(largeur));
                        if ui.button("Parcourir…").on_hover_text("Choisir un fichier").clicked() {
                            *parcourir = true;
                        }
                        r.changed()
                    })
                    .inner;
                change.then_some(ParamValue::Texte(x))
            } else {
                ui.add(egui::TextEdit::singleline(&mut x).desired_width(f32::INFINITY)).changed().then_some(ParamValue::Texte(x))
            }
        }
    };
    ui.add_space(4.0);
    resultat
}

/// Aide sous la liste « Son à analyser » : le cas de la carte son externe.
const AIDE_SOURCE_AUDIO: &str = "Pour une carte son externe, choisissez la sortie vers laquelle part le son (ex. sortie : … UMC404HD) ; sortie système = sortie par défaut de Windows.";

/// Choix fait dans la liste « Son à analyser » d'un `audio.analyse`.
enum ChoixAudio {
    /// Périphérique : une sortie (son joué par la machine) ou une entrée ; `""` : entrée par défaut.
    Peripherique(String),
    /// Mode Fichier (réglé ensuite avec « Parcourir… »).
    Fichier,
}

/// Entrée de la liste « Son à analyser » désignée par la valeur enregistrée `courant` : le nom lui-même
/// s'il est proposé, sinon l'entrée équivalente d'un ancien nom (« xxx.monitor » devient
/// « sortie : <description> », voir `equivalent`). `None` : nom inconnu, affiché « (indisponible) ».
fn entree_source(courant: &str, liste: &[(String, DeviceKind)], equivalent: impl Fn(&str) -> Option<String>) -> Option<String> {
    if liste.iter().any(|(nom, _)| nom == courant) {
        return Some(courant.to_string());
    }
    equivalent(courant).filter(|nom| liste.iter().any(|(propose, _)| propose == nom))
}

/// Entrées de la liste « Son à analyser » regroupées : (sorties, entrées), chacune dans l'ordre de la liste.
/// La sortie système, en tête, fait partie des sorties.
fn groupes_source(liste: &[(String, DeviceKind)]) -> (Vec<&str>, Vec<&str>) {
    let sorties = liste.iter().filter(|(_, g)| *g != DeviceKind::Input).map(|(nom, _)| nom.as_str()).collect();
    let entrees = liste.iter().filter(|(_, g)| *g == DeviceKind::Input).map(|(nom, _)| nom.as_str()).collect();
    (sorties, entrees)
}

/// Liste « Son à analyser » d'un `audio.analyse`, regroupée : le son joué par la machine (sorties),
/// les entrées (micro, carte son), puis le mode Fichier. Un ancien nom de monitor est affiché comme
/// la sortie qu'il désigne ; un nom vraiment inconnu reste sélectionné, marqué « indisponible ».
/// Renvoie le choix fait à cette image, s'il y en a un.
fn choix_source_audio(ui: &mut egui::Ui, noeud: NodeId, courant: &str, fichier: bool, liste: &[(String, DeviceKind)]) -> (Option<ChoixAudio>, Rect) {
    const ENTREE_DEFAUT: &str = "entrée par défaut du système";
    let entree = entree_source(courant, liste, projekt_audio::display_name);
    let connu = courant.is_empty() || entree.is_some();
    let texte = if fichier {
        "Fichier audio".to_string()
    } else if courant.is_empty() {
        ENTREE_DEFAUT.to_string()
    } else if let Some(nom) = &entree {
        nom.clone()
    } else {
        format!("{courant} (indisponible)")
    };
    // Entrée de la liste qui désigne la valeur (ancien nom compris) : la seule sélectionnée.
    let designee = entree.as_deref().filter(|_| !fichier);
    let (sorties, entrees) = groupes_source(liste);
    let largeur = (ui.available_width() - 8.0).max(80.0);
    let mut choisi = None;
    let liste_affichee = egui::ComboBox::from_id_salt(("peripherique", noeud.0)).selected_text(texte).width(largeur).show_ui(ui, |ui| {
        ui.label(egui::RichText::new("Son joué par la machine").strong());
        for nom in sorties {
            if ui.selectable_label(designee == Some(nom), nom).clicked() {
                choisi = Some(ChoixAudio::Peripherique(nom.to_string()));
            }
        }
        ui.separator();
        ui.label(egui::RichText::new("Entrées (micro, carte son)").strong());
        if ui.selectable_label(!fichier && courant.is_empty(), ENTREE_DEFAUT).clicked() {
            choisi = Some(ChoixAudio::Peripherique(String::new()));
        }
        for nom in entrees {
            if ui.selectable_label(designee == Some(nom), nom).clicked() {
                choisi = Some(ChoixAudio::Peripherique(nom.to_string()));
            }
        }
        if !connu {
            ui.separator();
            ui.label(egui::RichText::new("Indisponible").strong());
            ui.add_enabled(false, egui::Button::selectable(!fichier, format!("{courant} (indisponible)")));
        }
        ui.separator();
        let aide = "Analyser un fichier mp3, wav, flac ou ogg, choisi avec « Parcourir… » ci-dessous";
        if ui.selectable_label(fichier, "Fichier audio…").on_hover_text(aide).clicked() {
            choisi = Some(ChoixAudio::Fichier);
        }
    });
    (choisi, liste_affichee.response.rect)
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::History;

    fn ajouter_couleur(h: &mut History, x: f32) -> NodeId {
        h.apply(Command::AddNode { kind: "texture.couleur".into(), position: [x, 0.0], nom: None }).unwrap().created.unwrap()
    }

    /// Liste de test : sortie système, une sortie précise, une entrée et une seconde entrée.
    fn liste_test() -> Vec<(String, DeviceKind)> {
        vec![
            ("Micro".to_string(), DeviceKind::Input),
            (projekt_audio::SYSTEM_OUTPUT.to_string(), DeviceKind::SystemOutput),
            ("sortie : Carte USB".to_string(), DeviceKind::LoopbackOutput),
            ("Carte son".to_string(), DeviceKind::Input),
        ]
    }

    /// Équivalent d'un ancien nom de monitor, comme `projekt_audio::display_name` le fait pour
    /// une sortie connue (ici : une seule, « Carte USB »).
    fn equivalent_test(nom: &str) -> Option<String> {
        match nom {
            "alsa_output.usb.monitor" => Some("sortie : Carte USB".into()),
            "@DEFAULT_MONITOR@" => Some(projekt_audio::SYSTEM_OUTPUT.into()),
            _ => None,
        }
    }

    #[test]
    fn la_liste_regroupe_les_sorties_puis_les_entrees() {
        let liste = liste_test();
        let (sorties, entrees) = groupes_source(&liste);
        assert_eq!(sorties, [projekt_audio::SYSTEM_OUTPUT, "sortie : Carte USB"]);
        assert_eq!(entrees, ["Micro", "Carte son"]);
    }

    #[test]
    fn un_ancien_nom_de_monitor_est_reconnu_comme_sa_sortie() {
        let liste = liste_test();
        assert_eq!(
            entree_source("alsa_output.usb.monitor", &liste, equivalent_test).as_deref(),
            Some("sortie : Carte USB"),
            "pas « (indisponible) » : le son est bien capté"
        );
        assert_eq!(
            entree_source("@DEFAULT_MONITOR@", &liste, equivalent_test).as_deref(),
            Some(projekt_audio::SYSTEM_OUTPUT)
        );
        // Un nom déjà proposé reste tel quel, sans passer par l'équivalence.
        assert_eq!(entree_source("Micro", &liste, equivalent_test).as_deref(), Some("Micro"));
    }

    #[test]
    fn un_nom_inconnu_reste_indisponible() {
        let liste = liste_test();
        assert_eq!(entree_source("Débranchée", &liste, equivalent_test), None);
        assert_eq!(entree_source("alsa_output.absent.monitor", &liste, equivalent_test), None);
        // Équivalent connu mais absent de la liste courante : toujours indisponible.
        assert_eq!(entree_source("alsa_output.usb.monitor", &liste[..1], equivalent_test), None);
    }

    #[test]
    fn les_apercus_visibles_suivent_la_vue_et_la_selection() {
        let mut h = History::new(Graph::new());
        let a = ajouter_couleur(&mut h, 0.0);
        let b = ajouter_couleur(&mut h, 5000.0);
        let g = h.graph();
        let vue = Rect::from_min_size(pos2(-100.0, -100.0), vec2(1000.0, 1000.0));
        // Éditeur affiché : le nœud dans la vue, et la sélection même hors vue.
        assert_eq!(choisir_apercus(&g, None, &[b], true, Some(vue)), vec![a, b]);
        // Éditeur non affiché : seulement la sélection.
        assert_eq!(choisir_apercus(&g, None, &[b], false, Some(vue)), vec![b]);
        // Pas de zone connue : tous les nœuds du niveau.
        assert_eq!(choisir_apercus(&g, None, &[], true, None), vec![a, b]);
        // Identifiant inconnu ignoré, doublons retirés.
        assert_eq!(choisir_apercus(&g, None, &[NodeId(9999), a, a], false, None), vec![a]);
    }

    #[test]
    fn remonter_et_aller_au_noeud_visent_le_bon_niveau() {
        let mut h = History::new(Graph::new());
        let a = ajouter_couleur(&mut h, 0.0);
        let b = ajouter_couleur(&mut h, 300.0);
        h.apply(Command::Group { nodes: vec![a, b], nom: None }).unwrap();
        let g = h.graph();
        let c = g.nodes().find(|n| g.est_composant(n.id)).map(|n| n.id).expect("composant");
        assert_eq!(g.parent_de(a), Some(c));
        // Remonter depuis le composant : retour à la racine, composant quitté à sélectionner.
        assert_eq!(cible_remonter(&g, Some(c)), Some((None, c)));
        assert_eq!(cible_remonter(&g, None), None);
        // Aller à un nœud du composant depuis la racine : changement de niveau.
        assert_eq!(cible_aller_au_noeud(&g, None, a), Some((Some(c), true)));
        // Déjà dans le niveau du nœud : pas de changement, on cadre seulement.
        assert_eq!(cible_aller_au_noeud(&g, Some(c), b), Some((Some(c), false)));
        // Aller au composant lui-même depuis la racine : le niveau racine, sans changement.
        assert_eq!(cible_aller_au_noeud(&g, None, c), Some((None, false)));
        // Nœud inconnu : rien à faire.
        assert_eq!(cible_aller_au_noeud(&g, None, NodeId(9999)), None);
    }

    #[test]
    fn l_image_est_ajustee_sans_deformation() {
        let zone = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 400.0));
        let r = ajuster(zone, 16.0 / 9.0);
        assert!((r.width() / r.height() - 16.0 / 9.0).abs() < 1e-3);
        assert_eq!(r.height(), 400.0);
        assert_eq!(r.center(), zone.center());
        let haute = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 1000.0));
        let r = ajuster(haute, 16.0 / 9.0);
        assert_eq!(r.width(), 400.0);
        assert!((r.width() / r.height() - 16.0 / 9.0).abs() < 1e-3);
    }
}
