//! Interface eframe : éditeur de nœuds, panneau de paramètres, visionneuse, barre d'état,
//! fenêtre de sortie et fichiers.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui_wgpu::RenderState;
use egui::{Color32, Key, Modifiers, Pos2, Rect, ViewportBuilder, ViewportId, emath::TSTransform, pos2, vec2};
use egui_snarl::ui::{SnarlStyle, SnarlWidget};
use projekt_engine::Engine;
use projekt_graph::{Command, GenreCommentaire, NodeId, ParamDef, ParamValue, registry, resolution};

use crate::apercus::Apercus;
use crate::code::TamponCode;
use crate::commentaires::{self, EtatCommentaires};
use crate::courbes::HistoriqueCanaux;
use crate::presse_papiers::{self, Presse};
use crate::recherche;
use crate::ecrans::{self, Ecran};
use crate::gpu;
use crate::liaison;
use crate::projet::{Configuration, Projet};
use crate::sync::{self, Miroir, appliquer};
use crate::vue::{self, Recherche, Vue};

const AUTOSAVE: Duration = Duration::from_secs(3);

pub fn lancer(chemin: Option<PathBuf>) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default().with_title("Projekt").with_inner_size([1400.0, 860.0]),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: gpu::configuration_eframe(),
        ..Default::default()
    };
    eframe::run_native(
        "Projekt",
        options,
        Box::new(move |cc| {
            let rs = cc.wgpu_render_state.clone().ok_or("le rendu wgpu n'est pas disponible")?;
            Ok(Box::new(App::new(rs, chemin)))
        }),
    )
    .map_err(|e| e.to_string())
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
    BasculerSortie,
    PleinEcran,
    ChoisirEcran(Option<usize>),
    ChoisirSortie(NodeId),
    Redetecter,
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
}

/// Raccourcis affichés dans le menu Aide.
const RACCOURCIS: [(&str, &str); 18] = [
    ("Tab", "Rechercher et ajouter un nœud (flèches, Entrée)"),
    ("Clic droit", "Menu d'ajout, notes et cadres"),
    ("Clic, Maj+clic", "Sélectionner, ajouter à la sélection"),
    ("Maj+glisser", "Sélection par rectangle"),
    ("Ctrl+A", "Tout sélectionner"),
    ("Suppr", "Supprimer la sélection"),
    ("Ctrl+C / Ctrl+X", "Copier / couper la sélection (presse-papiers)"),
    ("Ctrl+V", "Coller à la position de la souris"),
    ("Ctrl+D", "Dupliquer la sélection"),
    ("Ctrl+Z / Ctrl+Maj+Z", "Annuler / rétablir"),
    ("F", "Cadrer la sélection"),
    ("Accueil", "Tout cadrer"),
    ("Ctrl+N / O / S", "Nouveau / ouvrir / enregistrer"),
    ("F11", "Plein écran de la sortie"),
    ("Échap", "Fermer la recherche ou une fenêtre"),
    ("Double-clic sur un cadre ou une note", "Modifier"),
    ("Poignée en bas à droite", "Redimensionner un cadre ou une note"),
    ("Glisser un cadre", "Déplace le cadre et les nœuds qu'il regroupe"),
];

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

struct Sortie {
    ouverte: bool,
    plein_ecran: bool,
    ecran: Option<usize>,
    noeud: Option<NodeId>,
    ecrans: Vec<Ecran>,
}

pub struct App {
    rs: RenderState,
    config: Configuration,
    projet: Projet,
    miroir: Miroir,
    moteur: Engine,
    apercus: Apercus,
    onglet: Onglet,
    selection: Vec<NodeId>,
    /// Sélection posée par l'application (Ctrl+A, collage) : l'éditeur ne sait pas la faire.
    selection_manuelle: Vec<NodeId>,
    selection_editeur: Vec<NodeId>,
    cible_vue: Option<TSTransform>,
    courbes: HistoriqueCanaux,
    commentaires: EtatCommentaires,
    aide: bool,
    tampon_code: TamponCode,
    message: Option<(String, Instant)>,
    geste: u64,
    debut: Instant,
    fps: f32,
    temps_rendu_ms: f32,
    dialogue: Option<Dialogue>,
    confirmation: Option<Remplacement>,
    recherche_menu: Recherche,
    recherche_tab: Option<(Pos2, Recherche)>,
    transform: TSTransform,
    rect_editeur: Rect,
    sortie: Sortie,
    derniere_sauvegarde: Instant,
    adaptateur: String,
}

impl App {
    fn new(rs: RenderState, chemin: Option<PathBuf>) -> Self {
        let config = Configuration::standard();
        let mut avertissements = vec![];
        let projet = match chemin.map(|c| Projet::ouvrir(&c)) {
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
        let message = (!avertissements.is_empty()).then(|| (avertissements.join(" ; "), Instant::now()));
        let moteur = Engine::new(rs.device.clone(), rs.queue.clone());
        let info = rs.adapter.get_info();
        Self {
            adaptateur: format!("{} ({:?})", info.name, info.backend),
            rs,
            config,
            projet,
            miroir: Miroir::nouveau(),
            moteur,
            apercus: Apercus::default(),
            onglet: Onglet::Editeur,
            selection: vec![],
            selection_manuelle: vec![],
            selection_editeur: vec![],
            cible_vue: None,
            courbes: HistoriqueCanaux::default(),
            commentaires: EtatCommentaires::default(),
            aide: false,
            tampon_code: TamponCode::default(),
            message,
            geste: 0,
            debut: Instant::now(),
            fps: 60.0,
            temps_rendu_ms: 0.0,
            dialogue: None,
            confirmation: None,
            recherche_menu: Recherche::default(),
            recherche_tab: None,
            transform: TSTransform::IDENTITY,
            rect_editeur: Rect::NOTHING,
            sortie: Sortie { ouverte: false, plein_ecran: false, ecran: None, noeud: None, ecrans: ecrans::detecter() },
            derniere_sauvegarde: Instant::now(),
        }
    }

    fn signaler(&mut self, texte: impl Into<String>) {
        self.message = Some((texte.into(), Instant::now()));
    }

    fn noeud_sortie(&self) -> Option<NodeId> {
        let g = self.projet.history.graph();
        self.sortie
            .noeud
            .filter(|n| g.node(*n).is_some_and(|x| x.kind == "sortie.ecran"))
            .or_else(|| g.nodes().find(|n| n.kind == "sortie.ecran").map(|n| n.id))
    }

    /// Change de projet : nouveau moteur (états propres) et éditeur reconstruit.
    fn remplacer_projet(&mut self, projet: Projet) {
        self.projet = projet;
        self.moteur = Engine::new(self.rs.device.clone(), self.rs.queue.clone());
        self.apercus.vider(&self.rs);
        self.miroir.reinitialiser();
        self.tampon_code = TamponCode::default();
        self.selection.clear();
        self.selection_manuelle.clear();
        self.selection_editeur.clear();
        self.courbes = HistoriqueCanaux::default();
        self.commentaires = EtatCommentaires::default();
        let _ = self.projet.sauvegarde_auto(&self.config);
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
        if self.projet.modifie() {
            self.confirmation = Some(r);
        } else {
            self.remplacer(r);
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
                    if !self.projet.modifie() {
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
            Act::BasculerSortie => self.sortie.ouverte = !self.sortie.ouverte,
            Act::PleinEcran => {
                self.sortie.ouverte = true;
                self.sortie.plein_ecran = !self.sortie.plein_ecran;
            }
            Act::ChoisirEcran(e) => self.sortie.ecran = e,
            Act::ChoisirSortie(n) => self.sortie.noeud = Some(n),
            Act::Redetecter => self.sortie.ecrans = ecrans::detecter(),
            Act::Copier => self.copier(ctx, false),
            Act::Couper => self.copier(ctx, true),
            Act::Coller => ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
            Act::Dupliquer => self.dupliquer(),
            Act::ToutSelectionner => self.tout_selectionner(),
            Act::Encadrer => self.encadrer_selection(),
            Act::AjouterCommentaire(genre) => {
                let c = self.transform.inverse() * self.rect_editeur.center();
                let taille = if genre == GenreCommentaire::Note { [220.0, 120.0] } else { [420.0, 280.0] };
                let commentaire = projekt_graph::Commentaire::nouveau(genre, [c.x - taille[0] / 2.0, c.y - taille[1] / 2.0], taille);
                if let Err(e) = appliquer(&mut self.projet.history, Command::AddComment { commentaire }, None) {
                    self.signaler(e);
                }
            }
            Act::Cadrer => self.cadrer(true),
            Act::Tout => self.cadrer(false),
            Act::Aide => self.aide = !self.aide,
            Act::Resolution(resolution) => {
                if let Err(e) = appliquer(&mut self.projet.history, Command::SetResolution { resolution }, None) {
                    self.signaler(e);
                }
            }
        }
    }

    fn enregistrer(&mut self, chemin: &std::path::Path) {
        self.envoyer_code(true);
        match self.projet.enregistrer_sous(chemin) {
            Ok(()) => self.signaler(format!("Enregistré : {}", chemin.display())),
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
                if self.projet.modifie() {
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
        });
        actes
    }

    /// Nœuds visés par les opérations de groupe (copier, dupliquer, supprimer…).
    fn noeuds_selectionnes(&self) -> Vec<NodeId> {
        let g = self.projet.history.graph();
        self.selection.iter().copied().filter(|n| g.node(*n).is_some()).collect()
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
        self.appliquer_collage(presse_papiers::commande_coller(self.projet.history.graph(), &presse, ancre));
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
        self.selection_manuelle = self.projet.history.graph().nodes().map(|n| n.id).collect();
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
        let ids: Vec<NodeId> = match (selection, self.noeuds_selectionnes()) {
            (true, s) if !s.is_empty() => s,
            _ => g.nodes().map(|n| n.id).collect(),
        };
        let mut boite = sync::boite_noeuds(g, &ids);
        if !selection || self.selection.is_empty() {
            for c in g.commentaires() {
                let (a, b) = (c.position, [c.position[0] + c.taille[0], c.position[1] + c.taille[1]]);
                boite = Some(match boite {
                    None => (a, b),
                    Some((m, x)) => ([m[0].min(a[0]), m[1].min(a[1])], [x[0].max(b[0]), x[1].max(b[1])]),
                });
            }
        }
        let Some((min, max)) = boite else { return };
        let zone = self.rect_editeur;
        if zone.width() < 10.0 || zone.height() < 10.0 {
            return;
        }
        let (w, h) = ((max[0] - min[0]).max(1.0), (max[1] - min[1]).max(1.0));
        let echelle = (zone.width() * 0.9 / w).min(zone.height() * 0.9 / h).clamp(0.1, 1.5);
        let centre = vec2((min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0);
        self.cible_vue = Some(TSTransform::new(zone.center().to_vec2() - centre * echelle, echelle));
    }

    fn fenetre_aide(&mut self, ctx: &egui::Context) {
        if !self.aide {
            return;
        }
        let mut ouverte = true;
        egui::Window::new("Raccourcis").open(&mut ouverte).collapsible(false).resizable(false).show(ctx, |ui| {
            egui::Grid::new("raccourcis").num_columns(2).spacing([24.0, 4.0]).show(ui, |ui| {
                for (touche, role) in RACCOURCIS {
                    ui.monospace(touche);
                    ui.label(role);
                    ui.end_row();
                }
            });
        });
        if !ouverte || ctx.input(|i| i.key_pressed(Key::Escape)) {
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
                for (t, a) in [("Cadrer la sélection  (F)", Act::Cadrer), ("Tout cadrer  (Accueil)", Act::Tout)] {
                    if ui.button(t).clicked() {
                        actes.push(a);
                        ui.close();
                    }
                }
            });
            ui.menu_button("Aide", |ui| {
                if ui.button("Raccourcis clavier").clicked() {
                    actes.push(Act::Aide);
                    ui.close();
                }
            });
            ui.menu_button("Sortie", |ui| {
                let mut ouverte = self.sortie.ouverte;
                if ui.checkbox(&mut ouverte, "Fenêtre de sortie").changed() {
                    actes.push(Act::BasculerSortie);
                }
                let mut plein = self.sortie.plein_ecran;
                if ui.checkbox(&mut plein, "Plein écran  (F11)").changed() {
                    actes.push(Act::PleinEcran);
                }
                ui.separator();
                ui.label("Écran");
                if ui.radio(self.sortie.ecran.is_none(), "Écran courant de la fenêtre").clicked() {
                    actes.push(Act::ChoisirEcran(None));
                }
                for (i, e) in self.sortie.ecrans.iter().enumerate() {
                    if ui.radio(self.sortie.ecran == Some(i), e.libelle()).clicked() {
                        actes.push(Act::ChoisirEcran(Some(i)));
                    }
                }
                if ui.button("Détecter les écrans").clicked() {
                    actes.push(Act::Redetecter);
                }
                ui.separator();
                let actuelle = self.projet.history.graph().resolution();
                ui.label(format!("Résolution du projet ({}x{})", actuelle[0], actuelle[1]));
                for r in RESOLUTIONS {
                    if ui.radio(actuelle == r, format!("{}x{}", r[0], r[1])).clicked() && actuelle != r {
                        actes.push(Act::Resolution(r));
                    }
                }
                let sorties: Vec<_> =
                    self.projet.history.graph().nodes().filter(|n| n.kind == "sortie.ecran").map(|n| (n.id, n.nom.clone())).collect();
                if sorties.len() > 1 {
                    ui.separator();
                    ui.label("Nœud de sortie");
                    let actuel = self.noeud_sortie();
                    for (id, nom) in sorties {
                        if ui.radio(actuel == Some(id), nom).clicked() {
                            actes.push(Act::ChoisirSortie(id));
                        }
                    }
                }
            });
        });
        actes
    }

    fn barre_etat(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let g = self.projet.history.graph();
            ui.monospace(format!("{:5.1} i/s", self.fps));
            ui.separator();
            ui.monospace(format!("rendu {:5.2} ms", self.temps_rendu_ms));
            ui.separator();
            ui.monospace(format!("révision {}", g.revision()));
            ui.separator();
            ui.label(format!("{} nœuds, {} liens", g.nodes().count(), g.links().count()));
            ui.separator();
            ui.label(&self.adaptateur);
            if let Some((m, _)) = &self.message {
                ui.separator();
                ui.colored_label(Color32::from_rgb(240, 200, 120), m);
            }
        });
    }

    fn editeur(&mut self, ui: &mut egui::Ui) {
        let id = egui::Id::unique("projekt-snarl");
        let mut message = None;
        let reponse = {
            let mut vue = Vue {
                history: &mut self.projet.history,
                moteur: &self.moteur,
                apercus: &self.apercus,
                geste: self.geste,
                message: &mut message,
                recherche: &mut self.recherche_menu,
                transform: &mut self.transform,
                cible: &mut self.cible_vue,
                courbes: &self.courbes,
                temps: self.debut.elapsed().as_secs_f32(),
                surlignes: &self.selection_manuelle,
            };
            SnarlWidget::new().id(id).style(SnarlStyle::new()).show(&mut self.miroir.snarl, &mut vue, ui)
        };
        self.rect_editeur = reponse.rect;
        if let Some(m) = message {
            self.signaler(m);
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
        self.selection = if self.selection_manuelle.is_empty() { de_l_editeur } else { self.selection_manuelle.clone() };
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
        ui.heading("Paramètres");
        let Some(n) = self.selection.last().copied() else {
            ui.label("Aucun nœud sélectionné.");
            return;
        };
        let Some(noeud) = self.projet.history.graph().node(n).cloned() else { return };
        let Some(def) = registry().get(&noeud.kind) else { return };
        ui.label(egui::RichText::new(&noeud.nom).strong());
        ui.weak(format!("{} ({})", def.libelle, def.id));
        if let Some(e) = self.moteur.erreur(n) {
            ui.colored_label(Color32::from_rgb(255, 130, 130), "Erreur");
            ui.monospace(e);
        }
        if let Some(i) = self.moteur.info(n) {
            ui.weak(i);
        }
        if let Some(a) = self.moteur.avertissement(n) {
            ui.colored_label(Color32::from_rgb(240, 190, 80), "Avertissement");
            ui.monospace(a);
        }
        ui.separator();
        let maintenant = Instant::now();
        let mut erreurs: Vec<String> = Vec::new();
        egui::ScrollArea::vertical().show(ui, |ui| {
            let fixee = noeud.params.get(resolution::PARAM_RESOLUTION).cloned().unwrap_or(ParamValue::Int(0))
                == ParamValue::Int(resolution::ModeResolution::Fixee as i32);
            for p in &def.parametres {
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
                if matches!(noeud.kind.as_str(), "texture.shader" | "texture.glsl") && p.id == "code" {
                    self.editeur_code(ui, n, maintenant, noeud.kind == "texture.glsl");
                    continue;
                }
                if noeud.kind == "texture.retroaction" && p.id == "cible" {
                    let liste: Vec<(NodeId, String)> =
                        self.projet.history.graph().nodes().filter(|x| x.id != n).map(|x| (x.id, x.nom.clone())).collect();
                    if let Some(nouveau) = selecteur_noeud(ui, p, &courant, &liste)
                        && let Err(e) = sync::regler(&mut self.projet.history, n, &p.id, nouveau, self.geste)
                    {
                        erreurs.push(e);
                    }
                    continue;
                }
                let liee = noeud.liaisons.contains_key(&p.id);
                let nouveau = ui.add_enabled_ui(!liee, |ui| widget_param(ui, p, &courant)).inner;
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
            }
        });
        for e in erreurs {
            self.signaler(e);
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
            let r = egui::Area::new(egui::Id::unique("recherche-tab")).order(egui::Order::Foreground).fixed_pos(*pos).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| menu_recherche(ui, texte))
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
            let insertion = recherche::lien_sous_point(g, [pos.x, pos.y], 15.0)
                .and_then(|l| recherche::commande_inserer_sur_lien(g, &kind, [pos.x, pos.y], &l));
            let fait = match insertion {
                Some((cmd, _)) => appliquer(&mut self.projet.history, cmd, None),
                None => Err(String::new()),
            };
            if fait.is_err()
                && let Err(e) = appliquer(&mut self.projet.history, Command::AddNode { kind, position: [pos.x, pos.y], nom: None }, None)
            {
                self.signaler(e);
            }
            fermer = true;
        }
        if fermer {
            self.recherche_tab = None;
        }
    }

    fn afficher_sortie(&mut self, ctx: &egui::Context) {
        if !self.sortie.ouverte {
            return;
        }
        let sortie = self.noeud_sortie();
        let tex = sortie.and_then(|n| self.apercus.id(n));
        let (l, h) = sortie.and_then(|n| self.moteur.taille(n)).unwrap_or(self.moteur.resolution());
        let ratio = l as f32 / h as f32;
        let plein = self.sortie.plein_ecran;
        let mut builder = ViewportBuilder::default().with_title("Projekt - Sortie").with_inner_size([960.0, 540.0]).with_fullscreen(plein);
        if plein {
            builder.monitor = self.sortie.ecran;
        }
        let (mut fermer, mut basculer, mut quitter) = (false, false, false);
        ctx.show_viewport_immediate(ViewportId::from_hash_of("projekt-sortie"), builder, |ui, _classe| {
            ui.ctx().input(|i| {
                fermer |= i.viewport().close_requested();
                basculer |= i.key_pressed(Key::F11);
                quitter |= plein && i.key_pressed(Key::Escape);
            });
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::BLACK)).show(ui, |ui| {
                let zone = ui.max_rect();
                ui.painter().rect_filled(zone, 0.0, Color32::BLACK);
                if let Some(t) = tex {
                    let r = ajuster(zone, ratio);
                    ui.painter().image(t, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
            });
        });
        if fermer {
            self.sortie.ouverte = false;
            self.sortie.plein_ecran = false;
        } else if basculer {
            self.sortie.plein_ecran = !self.sortie.plein_ecran;
        } else if quitter {
            self.sortie.plein_ecran = false;
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let maintenant = Instant::now();

        // Un geste (curseur, glisser) dure tant que le bouton de la souris reste enfoncé.
        if !ctx.input(|i| i.pointer.any_down()) {
            self.geste += 1;
        }
        let dt = ctx.input(|i| i.unstable_dt).max(1e-4);
        self.fps += (1.0 / dt - self.fps) * 0.1;
        if self.message.as_ref().is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(8)) {
            self.message = None;
        }

        // Raccourcis clavier.
        let mut actes = self.raccourcis(&ctx);
        if !ctx.egui_wants_keyboard_input() {
            let (suppr, tab) = ctx.input_mut(|i| {
                let s = i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace);
                let sur_editeur = i.pointer.hover_pos().is_some_and(|p| self.rect_editeur.contains(p));
                let t = sur_editeur && self.onglet == Onglet::Editeur && i.consume_key(Modifiers::NONE, Key::Tab);
                (s, t.then(|| i.pointer.hover_pos()).flatten())
            });
            if suppr && self.onglet == Onglet::Editeur {
                self.supprimer_selection();
            }
            if self.onglet == Onglet::Editeur {
                let (copier, couper, colle, dupliquer, tout, cadrer, accueil, echap) = ctx.input_mut(|i| {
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
                    )
                });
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
                }
            }
            if let Some(p) = tab {
                self.recherche_tab = Some((p, Recherche::default()));
            }
        }

        // Code en attente d'envoi, puis graphe vers éditeur, évaluation et aperçus.
        self.envoyer_code(false);
        if let Some(reste) = self.tampon_code.reste(maintenant) {
            ctx.request_repaint_after(reste);
        }
        self.miroir.reconcilier(self.projet.history.graph());
        let t0 = Instant::now();
        self.moteur.set_dossier_projet(self.projet.chemin.as_deref().and_then(std::path::Path::parent));
        let ids: Vec<NodeId> = self.projet.history.graph().nodes().map(|n| n.id).collect();
        if let Err(e) = self.moteur.evaluate(self.projet.history.graph(), self.debut.elapsed().as_secs_f32(), &ids) {
            self.signaler(e.to_string());
        }
        let temps = self.debut.elapsed().as_secs_f32();
        for &n in &ids {
            self.courbes.enregistrer(n, temps, self.moteur.canaux(n));
        }
        self.courbes.garder(|n| self.projet.history.graph().node(n).is_some());
        self.temps_rendu_ms += (t0.elapsed().as_secs_f32() * 1000.0 - self.temps_rendu_ms) * 0.1;
        self.apercus.mettre_a_jour(&self.moteur, self.projet.history.graph(), &self.rs);

        // Interface.
        egui::Panel::top("menu").show(ui, |ui| actes.extend(self.menu(ui)));
        egui::Panel::bottom("etat").show(ui, |ui| self.barre_etat(ui));
        egui::Panel::right("parametres").default_size(340.0).min_size(240.0).show(ui, |ui| self.panneau_parametres(ui));
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.onglet, Onglet::Editeur, "Éditeur");
                ui.selectable_value(&mut self.onglet, Onglet::Visionneuse, "Visionneuse");
                ui.weak("Tab : ajouter un nœud  |  Maj+glisser : sélection  |  Ctrl+C/X/V/D  |  F : cadrer  |  Aide > Raccourcis");
            });
            match self.onglet {
                Onglet::Editeur => self.editeur(ui),
                Onglet::Visionneuse => self.visionneuse(ui),
            }
        });
        if self.onglet == Onglet::Editeur {
            let erreurs = commentaires::afficher(&ctx, self.rect_editeur, self.transform, &mut self.projet.history, &mut self.commentaires, self.geste);
            for e in erreurs {
                self.signaler(e);
            }
        }
        for e in commentaires::fenetre_edition(&ctx, &mut self.projet.history, &mut self.commentaires) {
            self.signaler(e);
        }
        self.fenetre_aide(&ctx);
        self.recherche_tab(&ctx);
        self.fenetre_dialogue(&ctx);
        self.fenetre_confirmation(&ctx);
        for a in actes {
            self.executer(&ctx, a);
        }
        self.afficher_sortie(&ctx);

        // Enregistrement automatique.
        if self.projet.a_sauvegarder_auto() && self.derniere_sauvegarde.elapsed() > AUTOSAVE {
            self.derniere_sauvegarde = Instant::now();
            if let Err(e) = self.projet.sauvegarde_auto(&self.config) {
                self.signaler(e);
            }
        }

        // Le rendu continue à pleine cadence, même quand l'éditeur ne bouge pas.
        ctx.request_repaint();
    }

    fn on_exit(&mut self) {
        self.envoyer_code(true);
        let _ = self.projet.sauvegarde_auto(&self.config);
    }
}

/// Rectangle de rapport `ratio` centré dans `zone` (bandes noires, sans déformation).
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

fn menu_recherche(ui: &mut egui::Ui, texte: &mut Recherche) -> Option<String> {
    ui.label("Ajouter un nœud");
    vue::menu_ajout(ui, texte, true)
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

/// Contrôle d'un paramètre ; renvoie la nouvelle valeur si l'utilisateur l'a changée.
fn widget_param(ui: &mut egui::Ui, p: &ParamDef, courant: &ParamValue) -> Option<ParamValue> {
    let suffixe = p.unite.as_ref().map(|u| format!(" {u}")).unwrap_or_default();
    let plage = p.min.zip(p.max);
    ui.label(&p.libelle);
    let largeur = (ui.available_width() - 70.0).max(80.0);
    let resultat = match courant {
        ParamValue::Float(v) => {
            let mut x = *v;
            let r = match plage {
                Some((a, b)) => {
                    ui.spacing_mut().slider_width = largeur;
                    ui.add(egui::Slider::new(&mut x, a..=b).suffix(suffixe))
                }
                None => ui.add(egui::DragValue::new(&mut x).speed(0.01).suffix(suffixe)),
            };
            r.changed().then_some(ParamValue::Float(x))
        }
        ParamValue::Int(v) if !p.choix.is_empty() => {
            let mut x = *v;
            let texte = |i: i32| p.choix.get(i as usize).cloned().unwrap_or_else(|| i.to_string());
            let mut change = false;
            egui::ComboBox::from_id_salt(("choix", &p.id)).selected_text(texte(x)).width(largeur).show_ui(ui, |ui| {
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
                None => ui.add(egui::DragValue::new(&mut x).suffix(suffixe)),
            };
            r.changed().then_some(ParamValue::Int(x))
        }
        ParamValue::Bool(v) => {
            let mut x = *v;
            ui.checkbox(&mut x, &p.libelle).changed().then_some(ParamValue::Bool(x))
        }
        ParamValue::Vec2(v) => {
            let mut x = *v;
            let c = ui.horizontal(|ui| x.iter_mut().map(|c| ui.add(egui::DragValue::new(c).speed(0.01)).changed()).fold(false, |a, b| a | b)).inner;
            c.then_some(ParamValue::Vec2(x))
        }
        ParamValue::Vec3(v) => {
            let mut x = *v;
            let c = ui.horizontal(|ui| x.iter_mut().map(|c| ui.add(egui::DragValue::new(c).speed(0.01)).changed()).fold(false, |a, b| a | b)).inner;
            c.then_some(ParamValue::Vec3(x))
        }
        ParamValue::Couleur(v) => {
            let mut x = *v;
            ui.color_edit_button_rgba_unmultiplied(&mut x).changed().then_some(ParamValue::Couleur(x))
        }
        ParamValue::Texte(t) => {
            let mut x = t.clone();
            ui.add(egui::TextEdit::singleline(&mut x).desired_width(f32::INFINITY)).changed().then_some(ParamValue::Texte(x))
        }
    };
    ui.add_space(4.0);
    resultat
}

#[cfg(test)]
mod tests {
    use super::*;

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
