//! Interface « en direct » : barre d'outils (temps, aperçus, sortie, transport, charge), panneau de
//! gauche (bibliothèque et arborescence), glisser-déposer, menu des fils et état vide.

use egui::{Align, Layout, Sense, Shape, Stroke, StrokeKind};

use super::*;
use crate::aide::{self, ChoixVide};
use crate::catalogue::{Demande as DemandeCatalogue, GlisserNoeud};
use crate::deposer::{self, Depot};
use crate::mise_en_page::Gauche;
use crate::toasts::Niveau;

/// Source de transport montrée dans la barre d'outils.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SourceTransport {
    Ableton,
    Audio,
}

/// Menu contextuel d'un fil (clic droit), ouvert au point `pos` de l'écran.
pub(super) struct FilMenu {
    pub de: (NodeId, String),
    pub vers: (NodeId, String),
    pub pos: Pos2,
}

#[derive(Clone, Copy)]
enum Icone {
    Lecture,
    Pause,
    PleinEcran,
    Fenetres,
    Debut,
}

/// Bouton carré à icône dessinée (aucune dépendance à une police de symboles).
fn bouton_icone(
    ui: &mut egui::Ui,
    icone: Icone,
    actif: bool,
    couleur_active: Color32,
    aide: &str,
) -> egui::Response {
    let (rect, rep) = ui.allocate_exact_size(vec2(30.0, 26.0), Sense::click());
    let rep = rep.on_hover_text(aide);
    let activable = ui.is_enabled();
    let fond = if actif {
        couleur_active.gamma_multiply(0.28)
    } else if rep.hovered() && activable {
        Color32::from_rgb(58, 63, 76)
    } else {
        Color32::from_rgb(42, 45, 53)
    };
    let p = ui.painter();
    p.rect_filled(rect, 5.0, fond);
    p.rect_stroke(
        rect,
        5.0,
        Stroke::new(
            1.0,
            if actif {
                couleur_active.gamma_multiply(0.8)
            } else if rep.hovered() && activable {
                theme::ACCENT
            } else {
                Color32::from_rgb(58, 62, 72)
            },
        ),
        StrokeKind::Inside,
    );
    let c = rect.center();
    let col = if !activable {
        theme::TEXTE_DOUX.gamma_multiply(0.45)
    } else if actif {
        couleur_active
    } else {
        theme::TEXTE
    };
    match icone {
        Icone::Lecture => {
            p.add(Shape::convex_polygon(
                vec![
                    c + vec2(-4.0, -6.5),
                    c + vec2(-4.0, 6.5),
                    c + vec2(6.5, 0.0),
                ],
                col,
                Stroke::NONE,
            ));
        }
        Icone::Pause => {
            for dx in [-5.0, 1.5] {
                p.rect_filled(
                    egui::Rect::from_min_size(c + vec2(dx, -6.0), vec2(3.5, 12.0)),
                    1.0,
                    col,
                );
            }
        }
        Icone::Debut => {
            p.rect_filled(
                egui::Rect::from_min_size(c + vec2(-6.0, -6.0), vec2(2.5, 12.0)),
                1.0,
                col,
            );
            p.add(Shape::convex_polygon(
                vec![c + vec2(6.0, -6.0), c + vec2(6.0, 6.0), c + vec2(-3.0, 0.0)],
                col,
                Stroke::NONE,
            ));
        }
        Icone::PleinEcran => {
            let s = Stroke::new(1.8, col);
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let coin = c + vec2(sx * 6.5, sy * 5.5);
                p.line_segment([coin, coin + vec2(-sx * 4.0, 0.0)], s);
                p.line_segment([coin, coin + vec2(0.0, -sy * 4.0)], s);
            }
        }
        Icone::Fenetres => {
            let s = Stroke::new(1.5, col);
            p.rect_stroke(
                egui::Rect::from_min_size(c + vec2(-7.0, -6.0), vec2(10.0, 8.0)),
                1.5,
                s,
                StrokeKind::Inside,
            );
            p.rect_stroke(
                egui::Rect::from_min_size(c + vec2(-3.0, -2.0), vec2(10.0, 8.0)),
                1.5,
                s,
                StrokeKind::Inside,
            );
        }
    }
    rep
}

/// Temps `m:ss` d'une position en secondes.
fn mmss(s: f32) -> String {
    let s = if s.is_finite() { s.max(0.0) } else { 0.0 } as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Séparateur vertical fin entre deux groupes de la barre d'outils.
fn separateur(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 22.0), Sense::hover());
    ui.painter().line_segment(
        [
            rect.center_top() + vec2(0.0, 2.0),
            rect.center_bottom() - vec2(0.0, 2.0),
        ],
        Stroke::new(1.0, theme::BORD),
    );
}

impl App {
    /// Notification (toast) d'un niveau donné.
    pub(super) fn notifier(&mut self, niveau: Niveau, texte: impl Into<String>) {
        self.toasts.pousser(niveau, texte, Instant::now());
    }

    /// Premier Lecteur audio du projet, en priorité celui qui est sélectionné.
    pub(super) fn lecteur_principal(&self) -> Option<NodeId> {
        let g = self.projet.history.graph();
        let est = |n: NodeId| g.node(n).is_some_and(|x| x.kind == "audio.player");
        self.selection
            .iter()
            .copied()
            .find(|n| est(*n))
            .or_else(|| g.nodes().find(|n| n.kind == "audio.player").map(|n| n.id))
    }

    pub(super) fn source_effective(&self) -> SourceTransport {
        self.source_transport
            .unwrap_or(if self.lecteur_principal().is_some() {
                SourceTransport::Audio
            } else {
                SourceTransport::Ableton
            })
    }

    fn canal_lecteur(&self, n: NodeId, nom: &str) -> f32 {
        self.moteur
            .channels(n)
            .iter()
            .find(|(c, _)| c == nom)
            .map_or(0.0, |(_, v)| *v)
    }

    /// Barre d'outils sous le menu : temps, aperçus, sortie, transport, cadence et charge.
    pub(super) fn barre_outils(&mut self, ui: &mut egui::Ui) -> Vec<Act> {
        let mut actes = vec![];
        let mut mode = None;
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            // Temps du projet.
            let en_pause = self.reglages.horloge.en_pause();
            let aide = if en_pause { "Reprendre le temps du projet (Espace)" } else { "Mettre le temps du projet en pause (Espace). La sortie reste affichée." };
            if bouton_icone(ui, if en_pause { Icone::Lecture } else { Icone::Pause }, en_pause, theme::AVERTISSEMENT, aide).clicked() {
                actes.push(Act::BasculerPause);
            }
            let t = self.reglages.horloge.temps(Instant::now());
            ui.label(RichText::new(format!("{}:{:04.1}", (t as u32) / 60, t % 60.0)).monospace().color(if en_pause { theme::AVERTISSEMENT } else { theme::TEXTE }))
                .on_hover_text("Temps du projet (les nœuds temporels et la rétroaction suivent ce temps)");
            separateur(ui);

            // Mode d'aperçu.
            ui.label(RichText::new("Aperçus").color(theme::TEXTE_DOUX)).on_hover_text("Quelles miniatures sont calculées en temps réel");
            egui::Frame::new().fill(theme::FOND_CREUX).corner_radius(egui::CornerRadius::same(6)).inner_margin(egui::Margin::same(2)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for m in ModeApercu::TOUS {
                    if ui.selectable_label(self.reglages.mode == m, m.libelle()).on_hover_text(m.description()).clicked() {
                        mode = Some(m);
                    }
                }
            });
            separateur(ui);

            // Limite de cadence de rendu (moteur et sorties).
            ui.label(RichText::new("Cadence").color(theme::TEXTE_DOUX)).on_hover_text(
                "Limite de cadence de rendu : moteur et sorties. Illimitée : aucune attente, la présentation ne se synchronise pas sur l'écran. Synchro écran : une image par rafraîchissement.",
            );
            egui::ComboBox::from_id_salt("limite_cadence").selected_text(self.limite_cadence.libelle()).width(104.0).show_ui(ui, |ui| {
                for l in crate::cadence::Limite::TOUTES {
                    ui.selectable_value(&mut self.limite_cadence, l, l.libelle());
                }
            });
            separateur(ui);

            // Sortie.
            let a_sortie = !self.noeuds_sortie().is_empty();
            ui.add_enabled_ui(a_sortie, |ui| {
                let aide_plein = if a_sortie { "Plein écran des sorties (F11)" } else { "Aucun nœud Sortie écran dans le projet" };
                let plein = self.sorties.values().any(|f| f.plein_ecran);
                if bouton_icone(ui, Icone::PleinEcran, plein, theme::ACCENT, aide_plein).clicked() {
                    actes.push(Act::PleinEcran);
                }
                let aide_fenetres = if a_sortie { "Ouvrir les fenêtres de sortie" } else { "Aucun nœud Sortie écran dans le projet" };
                let ouvertes = self.sorties.values().any(|f| f.ouverte);
                if bouton_icone(ui, Icone::Fenetres, ouvertes, theme::ACCENT, aide_fenetres).clicked() {
                    actes.push(Act::OuvrirSorties);
                }
            });
            separateur(ui);

            // Source de transport.
            let source = self.source_effective();
            ui.label(RichText::new("Transport").color(theme::TEXTE_DOUX)).on_hover_text("Ce qui pilote le temps musical : Ableton Live (Projekt Link) ou le Lecteur audio du projet");
            egui::Frame::new().fill(theme::FOND_CREUX).corner_radius(egui::CornerRadius::same(6)).inner_margin(egui::Margin::same(2)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (s, t, aide) in [
                    (SourceTransport::Ableton, "Ableton", "Transport reçu d'Ableton Live par Projekt Link"),
                    (SourceTransport::Audio, "Lecteur audio", "Fichier joué par un nœud Lecteur audio du projet"),
                ] {
                    if ui.selectable_label(source == s, t).on_hover_text(aide).clicked() {
                        self.source_transport = Some(s);
                    }
                }
            });
            match source {
                SourceTransport::Ableton => self.indicateur_ableton(ui),
                SourceTransport::Audio => self.transport_audio(ui, &mut actes),
            }

            // Cadence et charge, à droite.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.indicateur_charge(ui));
        });
        ui.add_space(3.0);
        if let Some(m) = mode {
            self.definir_mode(m);
        }
        actes
    }

    /// Lecture, pause, position et temps du Lecteur audio du projet.
    fn transport_audio(&mut self, ui: &mut egui::Ui, actes: &mut Vec<Act>) {
        let Some(n) = self.lecteur_principal() else {
            ui.label(RichText::new("Aucun lecteur audio").color(theme::TEXTE_DOUX))
                .on_hover_text("Déposez un fichier audio dans l'éditeur, ou ajoutez un nœud Lecteur audio depuis la bibliothèque");
            return;
        };
        let joue = self.canal_lecteur(n, "playing") > 0.5;
        let (pos, duree) = (
            self.canal_lecteur(n, "position"),
            self.canal_lecteur(n, "duration"),
        );
        let nom = self
            .projet
            .history
            .graph()
            .node(n)
            .map(|x| x.name.clone())
            .unwrap_or_default();
        if bouton_icone(
            ui,
            Icone::Debut,
            false,
            theme::ACCENT,
            "Revenir au début du fichier",
        )
        .clicked()
        {
            actes.push(Act::LecteurAller(n, 0.0));
        }
        let aide = if joue {
            "Mettre le lecteur audio en pause"
        } else {
            "Lire le fichier audio"
        };
        if bouton_icone(
            ui,
            if joue { Icone::Pause } else { Icone::Lecture },
            joue,
            theme::OK,
            aide,
        )
        .clicked()
        {
            actes.push(if joue {
                Act::LecteurPause(n)
            } else {
                Act::LecteurLecture(n)
            });
        }
        let mut valeur = self
            .seek
            .map_or(pos, |(_, v)| v)
            .clamp(0.0, duree.max(0.001));
        ui.spacing_mut().slider_width = 150.0;
        let rep = ui.add_enabled(
            duree > 0.0,
            egui::Slider::new(&mut valeur, 0.0..=duree.max(0.001)).show_value(false),
        );
        let rep = rep.on_hover_text(format!(
            "Position dans « {nom} » : cliquer ou glisser pour se déplacer"
        ));
        if rep.dragged() {
            self.seek = Some((n, valeur));
        } else if rep.drag_stopped() || rep.changed() {
            actes.push(Act::LecteurAller(n, valeur));
            self.seek = None;
        }
        ui.label(RichText::new(format!("{} / {}", mmss(valeur), mmss(duree))).monospace())
            .on_hover_text("Position et durée du fichier");
    }

    /// Cadence (i/s) et charge de l'évaluation (barre : part du budget d'une image à 60 i/s).
    fn indicateur_charge(&mut self, ui: &mut egui::Ui) {
        let couleur = if self.fps >= 50.0 {
            theme::OK
        } else if self.fps >= 25.0 {
            theme::AVERTISSEMENT
        } else {
            theme::ERREUR_TEXTE
        };
        let part = (self.temps_rendu_ms / (1000.0 / 60.0)).clamp(0.0, 1.0);
        let couleur_charge = if part < 0.6 {
            theme::OK
        } else if part < 0.9 {
            theme::AVERTISSEMENT
        } else {
            theme::ERREUR_TEXTE
        };
        let aide = format!(
            "Cadence de l'interface : {:.0} i/s.\nCoût de l'évaluation et des aperçus : {:.2} ms par image (la barre montre la part du budget de 16,7 ms à 60 i/s).",
            self.fps, self.temps_rendu_ms
        );
        let (zone, rep) = ui.allocate_exact_size(vec2(58.0, 12.0), Sense::hover());
        rep.on_hover_text(aide.clone());
        ui.painter().rect_filled(zone, 3.0, theme::FOND_CREUX);
        ui.painter().rect_filled(
            egui::Rect::from_min_size(
                zone.min,
                vec2((zone.width() * part).max(2.0), zone.height()),
            ),
            3.0,
            couleur_charge,
        );
        ui.label(
            RichText::new(format!("{:4.0} i/s", self.fps))
                .monospace()
                .color(couleur),
        )
        .on_hover_text(aide);
        let (pastille, _) = ui.allocate_exact_size(vec2(9.0, 9.0), Sense::hover());
        ui.painter().circle_filled(pastille.center(), 4.0, couleur);
    }

    /// Panneau de gauche : onglets Bibliothèque et Arborescence.
    pub(super) fn panneau_gauche(&mut self, ui: &mut egui::Ui) -> Vec<Act> {
        let mut actes = vec![];
        ui.horizontal(|ui| {
            for (g, t, aide) in [
                (
                    Gauche::Bibliotheque,
                    "Bibliothèque",
                    "Types de nœuds par catégorie (Ctrl+B)",
                ),
                (
                    Gauche::Arborescence,
                    "Arborescence",
                    "Arbre du projet : composants et nœuds (Ctrl+E)",
                ),
            ] {
                if ui
                    .selectable_label(self.mep.onglet_gauche == g, t)
                    .on_hover_text(aide)
                    .clicked()
                {
                    self.mep.onglet_gauche = g;
                }
            }
        });
        ui.separator();
        match self.mep.onglet_gauche {
            Gauche::Bibliotheque => {
                if let Some(DemandeCatalogue::Ajouter(kind)) =
                    self.catalogue.afficher(ui, self.niveau().is_some())
                {
                    actes.push(Act::AjouterNoeud(kind));
                }
            }
            Gauche::Arborescence => self.arborescence(ui),
        }
        actes
    }

    /// Ouvre la bibliothèque et met le curseur dans sa recherche (Ctrl+B).
    pub(super) fn ouvrir_bibliotheque(&mut self) {
        self.mep.gauche_ouvert = true;
        self.mep.onglet_gauche = Gauche::Bibliotheque;
        self.catalogue.focus_recherche = true;
    }

    /// Mémorise la mise en page quand elle a changé et que plus aucun séparateur n'est tiré.
    pub(super) fn memoriser_mise_en_page(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.pointer.any_down()) || self.mep.equivalente(&self.mep_memorisee) {
            return;
        }
        match self.config.memoriser_mise_en_page(&self.mep) {
            Ok(()) => self.mep_memorisee = self.mep,
            Err(e) => {
                self.mep_memorisee = self.mep;
                self.notifier(Niveau::Erreur, e);
            }
        }
    }

    /// Point du graphe sous le pointeur (ou, à défaut, le dernier connu dans l'éditeur, ou le centre).
    pub(super) fn point_depot(&self, ctx: &egui::Context) -> [f32; 2] {
        let ecran = ctx
            .input(|i| i.pointer.latest_pos())
            .filter(|p| self.rect_editeur.contains(*p))
            .or(self.dernier_curseur)
            .unwrap_or(self.rect_editeur.center());
        let p = self.transform.inverse() * ecran;
        if p.x.is_finite() && p.y.is_finite() {
            [p.x, p.y]
        } else {
            [0.0, 0.0]
        }
    }

    /// Crée un nœud du type donné (paramètre `fichier` posé si besoin) et le sélectionne.
    pub(super) fn creer_noeud(
        &mut self,
        kind: &str,
        position: [f32; 2],
        fichier: Option<&Path>,
    ) -> Option<NodeId> {
        let niveau = self.niveau();
        let mut cmd = match g_ajout(self.projet.history.graph(), kind, position, niveau) {
            Ok(c) => c,
            Err(e) => {
                self.notifier(Niveau::Erreur, e);
                return None;
            }
        };
        if let (Some(f), Command::AddNode { name, .. }) = (fichier, &mut cmd)
            && let Some(stem) = f.file_stem()
        {
            *name = Some(stem.to_string_lossy().into_owned());
        }
        let id = match appliquer(&mut self.projet.history, cmd, None) {
            Ok(Some(id)) => id,
            Ok(None) => return None,
            Err(e) => {
                self.notifier(Niveau::Erreur, e);
                return None;
            }
        };
        if let Some(f) = fichier {
            let valeur = deposer::chemin_pour_projet(
                f,
                self.projet.chemin.as_deref().and_then(Path::parent),
            );
            let cmd = Command::SetParam {
                node: id,
                param: "file".into(),
                value: ParamValue::Text(valeur),
            };
            if let Err(e) = appliquer(&mut self.projet.history, cmd, None) {
                self.notifier(Niveau::Erreur, e);
            }
        }
        self.selection_manuelle = vec![id];
        self.selection = vec![id];
        Some(id)
    }

    /// Point du graphe au centre de l'éditeur (ajout par double-clic dans la bibliothèque).
    pub(super) fn centre_editeur(&self) -> [f32; 2] {
        let c = self.transform.inverse() * self.rect_editeur.center();
        if c.x.is_finite() && c.y.is_finite() {
            [c.x - 84.0, c.y - 40.0]
        } else {
            [0.0, 0.0]
        }
    }

    /// Fichiers déposés : le type donne le nœud, créé à l'endroit du dépôt.
    pub(super) fn deposer_fichiers(&mut self, chemins: Vec<PathBuf>, origine: [f32; 2]) {
        let positions = deposer::positions(origine, chemins.len());
        let mut crees = Vec::new();
        let mut ignores = 0;
        let mut projet_a_ouvrir = None;
        for (c, pos) in chemins.iter().zip(positions) {
            match deposer::classer(c) {
                Some(Depot::Noeud(kind)) => crees.extend(self.creer_noeud(kind, pos, Some(c))),
                Some(Depot::Composant) => self.importer(c),
                Some(Depot::Projet) => projet_a_ouvrir = projet_a_ouvrir.or(Some(c.clone())),
                None => ignores += 1,
            }
        }
        if !crees.is_empty() {
            self.selection_manuelle = crees.clone();
            self.selection = crees.clone();
            self.notifier(
                Niveau::Succes,
                if crees.len() == 1 {
                    "Nœud créé depuis le fichier déposé".to_string()
                } else {
                    format!("{} nœuds créés depuis les fichiers déposés", crees.len())
                },
            );
        }
        if ignores > 0 {
            self.notifier(Niveau::Avertissement, format!("{ignores} fichier(s) non pris en charge (vidéo, image, audio, glTF et .projekt-comp)"));
        }
        if let Some(p) = projet_a_ouvrir {
            self.demander_remplacement(Remplacement::Ouvrir(p));
        }
    }

    /// Glisser-déposer : nœud glissé depuis la bibliothèque, fichiers venus du gestionnaire de fichiers.
    pub(super) fn gerer_depots(&mut self, ctx: &egui::Context) {
        if let Some(p) = ctx
            .input(|i| i.pointer.latest_pos())
            .filter(|p| self.rect_editeur.contains(*p))
        {
            self.dernier_curseur = Some(p);
        }
        // Nœud glissé depuis la bibliothèque.
        if egui::DragAndDrop::has_payload_of_type::<GlisserNoeud>(ctx) {
            let pos = ctx.input(|i| i.pointer.latest_pos());
            let sur =
                pos.filter(|p| self.rect_editeur.contains(*p) && self.onglet == Onglet::Editeur);
            if sur.is_some() {
                ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::unique("zone-depot"),
                ))
                .rect_stroke(
                    self.rect_editeur.shrink(3.0),
                    6.0,
                    Stroke::new(2.0, theme::ACCENT.gamma_multiply(0.8)),
                    StrokeKind::Inside,
                );
            }
            if ctx.input(|i| i.pointer.any_released()) {
                let charge = egui::DragAndDrop::take_payload::<GlisserNoeud>(ctx);
                if let (Some(charge), Some(p)) = (charge, sur) {
                    let g = self.transform.inverse() * p;
                    self.creer_noeud(&charge.0, [g.x - 84.0, g.y - 12.0], None);
                }
            }
        }
        // Fichiers survolés : surcouche qui annonce ce qui sera créé.
        let survoles: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .hovered_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !survoles.is_empty() {
            let peintre = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("surcouche-depot"),
            ));
            let zone = self.rect_editeur;
            peintre.rect_filled(zone, 0.0, Color32::from_black_alpha(120));
            peintre.rect_stroke(
                zone.shrink(6.0),
                8.0,
                Stroke::new(2.0, theme::ACCENT),
                StrokeKind::Inside,
            );
            peintre.text(
                zone.center() - vec2(0.0, 14.0),
                egui::Align2::CENTER_CENTER,
                "Déposer pour créer",
                egui::FontId::proportional(22.0),
                theme::TEXTE_ENTETE,
            );
            peintre.text(
                zone.center() + vec2(0.0, 18.0),
                egui::Align2::CENTER_CENTER,
                deposer::resume(&survoles),
                egui::FontId::proportional(14.0),
                theme::TEXTE_DOUX,
            );
        }
        let deposes: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !deposes.is_empty() {
            let origine = self.point_depot(ctx);
            self.deposer_fichiers(deposes, origine);
        }
    }

    /// Exécute les demandes des menus contextuels de l'éditeur.
    pub(super) fn traiter_demandes(
        &mut self,
        ctx: &egui::Context,
        demandes: Vec<crate::vue::Demande>,
    ) -> Vec<Act> {
        use crate::vue::Demande as D;
        let mut actes = vec![];
        for d in demandes {
            match d {
                D::Selectionner(n) => {
                    if !self.selection.contains(&n) {
                        self.selection_manuelle = vec![n];
                        self.selection = vec![n];
                    }
                }
                D::Copier => actes.push(Act::Copier),
                D::Couper => actes.push(Act::Couper),
                D::Dupliquer => actes.push(Act::Dupliquer),
                D::Grouper => actes.push(Act::Grouper),
                D::Epingler(n) => {
                    if !self.epingles.remove(&n) {
                        self.epingles.insert(n);
                    }
                }
                D::Cadrer(n) => {
                    self.selection_manuelle = vec![n];
                    self.selection = vec![n];
                    actes.push(Act::Cadrer);
                }
                D::BasculerSortie(n) => actes.push(Act::BasculerSortie(n)),
                D::PleinEcranSortie(n) => actes.push(Act::PleinEcranSortie(n)),
                D::LecteurLecture(n) => {
                    let joue = self.canal_lecteur(n, "playing") > 0.5;
                    actes.push(if joue {
                        Act::LecteurPause(n)
                    } else {
                        Act::LecteurLecture(n)
                    });
                }
                D::LecteurDebut(n) => actes.push(Act::LecteurAller(n, 0.0)),
                D::Coller => actes.push(Act::Coller),
                D::ToutSelectionner => actes.push(Act::ToutSelectionner),
                D::Ranger => actes.push(Act::Ranger),
                D::ToutCadrer => actes.push(Act::Tout),
                D::Fil { de, vers, pos } => self.menu_fil = Some(FilMenu { de, vers, pos }),
            }
        }
        let _ = ctx;
        actes
    }

    /// Menu contextuel d'un fil : délier, aller à ses extrémités.
    pub(super) fn menu_fil(&mut self, ctx: &egui::Context) {
        let Some(f) = self.menu_fil.as_ref() else {
            return;
        };
        let (de, vers, pos) = (f.de.clone(), f.vers.clone(), f.pos);
        let g = self.projet.history.graph();
        let nom = |n: NodeId| {
            g.node(n)
                .map(|x| x.name.clone())
                .unwrap_or_else(|| "?".into())
        };
        let titre = format!("{} vers {}", nom(de.0), nom(vers.0));
        let detail = format!("{} vers {}", de.1, vers.1);
        let mut fermer = false;
        let mut delier = false;
        let mut aller = None;
        let zone = egui::Area::new(egui::Id::unique("menu-fil"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(200.0);
                    ui.label(RichText::new(theme::tronquer(&titre, 34)).strong());
                    ui.label(RichText::new(detail).small().color(theme::TEXTE_DOUX));
                    ui.separator();
                    ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                        if ui
                            .button("Délier")
                            .on_hover_text("Retire ce fil (annulable avec Ctrl+Z)")
                            .clicked()
                        {
                            delier = true;
                        }
                        if ui
                            .button("Aller au nœud source")
                            .on_hover_text("Sélectionne et cadre le nœud d'où part le fil")
                            .clicked()
                        {
                            aller = Some(de.0);
                        }
                        if ui
                            .button("Aller au nœud destination")
                            .on_hover_text("Sélectionne et cadre le nœud où arrive le fil")
                            .clicked()
                        {
                            aller = Some(vers.0);
                        }
                    });
                });
            });
        let dehors = ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !zone.response.rect.contains(p))
        });
        if dehors || ctx.input(|i| i.key_pressed(Key::Escape)) || delier || aller.is_some() {
            fermer = true;
        }
        if delier
            && let Err(e) = appliquer(
                &mut self.projet.history,
                Command::Disconnect {
                    from: de.clone(),
                    to: vers.clone(),
                },
                None,
            )
        {
            self.notifier(Niveau::Erreur, e);
        }
        if let Some(n) = aller {
            self.aller_au_noeud(n);
        }
        if fermer {
            self.menu_fil = None;
        }
    }

    /// État vide d'un projet sans nœud : gestes de départ et exemples.
    pub(super) fn etat_vide(&mut self, ctx: &egui::Context) {
        if self.onglet != Onglet::Editeur
            || self.rect_editeur.width() < 460.0
            || self.niveau().is_some()
        {
            return;
        }
        if self.projet.history.graph().nodes().next().is_some() {
            return;
        }
        match aide::etat_vide(ctx, self.rect_editeur, &self.exemples) {
            Some(ChoixVide::Exemple(p)) => self.demander_remplacement(Remplacement::Ouvrir(p)),
            Some(ChoixVide::Bibliotheque) => self.ouvrir_bibliotheque(),
            Some(ChoixVide::Ouvrir) => self.executer(ctx, Act::Ouvrir),
            Some(ChoixVide::ImporterComposant) => self.executer(ctx, Act::ImporterFichier),
            None => {}
        }
    }
}
