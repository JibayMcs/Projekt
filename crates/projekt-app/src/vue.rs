//! Affichage des nœuds dans egui-snarl. Toute action de l'utilisateur est traduite en
//! `Command` appliquée par l'`History` : le viewer ne touche jamais au graphe directement
//! (ni au `Snarl`, qui est resynchronisé depuis le graphe à l'image suivante).

use std::time::Instant;

use egui::{Color32, Rect, Stroke, emath::TSTransform, vec2};
use egui_snarl::ui::{PinInfo, SnarlViewer};
use egui_snarl::{InPin, NodeId as SNode, OutPin, Snarl};
use projekt_engine::Engine;
use projekt_graph::{Command, Commentaire, GenreCommentaire, History, NodeId, ParamValue, PortRef, PortType, composant, registry};

use crate::apercus::Apercus;
use crate::courbes::{self, HistoriqueCanaux};
use crate::recherche::rechercher;
use crate::sync::{self, ECHELLE_EDITEUR, appliquer};
use crate::theme;

pub use crate::theme::couleur_port;

pub const MINIATURE: egui::Vec2 = egui::vec2(168.0, 94.5);

/// Nœud calculé montré par un composant : la source de sa première sortie Texture.
pub fn apercu_de_composant(g: &projekt_graph::Graph, c: NodeId) -> Option<NodeId> {
    let p = g.sorties_de(c).into_iter().find(|p| p.type_ == PortType::Texture)?;
    let s = g.port_du_composant(c, &p.nom, false)?;
    g.source_effective(&PortRef { node: s, port: composant::PORT_SORTIE_INTERNE.into() })
}

/// Plage du zoom de l'éditeur (pixels d'écran par unité du graphe).
pub const ZOOM_MIN: f32 = 0.2;
pub const ZOOM_MAX: f32 = 3.0;
/// Sensibilité du zoom à la molette (egui : 1/200 par défaut).
pub const VITESSE_MOLETTE: f32 = 1.0 / 350.0;
/// Vitesse du zoom animé : part du chemin parcourue par seconde (exponentielle).
const VITESSE_ZOOM: f32 = 16.0;

/// Style de l'éditeur : texte net à tous les zooms (le style est dessiné à l'échelle maximale
/// puis la scène est réduite : voir [`ECHELLE_EDITEUR`]), plage de zoom, et apparence (cartes aux
/// coins arrondis avec ombre, ports sur le bord, fils courbes, grille discrète). Les valeurs sont
/// données à l'échelle 1 : egui-snarl les agrandit lui-même.
pub fn style_editeur() -> egui_snarl::ui::SnarlStyle {
    use egui::{CornerRadius, Margin, Shadow};
    use egui_snarl::ui::{BackgroundPattern, Grid, NodeLayout, PinPlacement, SelectionStyle, WireStyle};
    let mut style = egui_snarl::ui::SnarlStyle::new();
    style.crisp_magnified_text = Some(true);
    style.min_scale = Some(ZOOM_MIN);
    style.max_scale = Some(ZOOM_MAX);
    // Empilé : l'entête, les entrées, le corps (aperçu) puis les sorties. Étroit : la largeur du
    // nœud est celle de son contenu, et les nœuds ne se chevauchent plus.
    style.node_layout = Some(NodeLayout::sandwich());
    style.pin_placement = Some(PinPlacement::Edge);
    style.pin_size = Some(11.0);
    style.pin_stroke = Some(Stroke::new(1.5, theme::FOND_NOEUD));
    style.wire_width = Some(2.4);
    style.wire_style = Some(WireStyle::Bezier3);
    style.wire_smoothness = Some(1.0);
    style.header_drag_space = Some(vec2(0.0, 0.0));
    style.collapsible = Some(false);
    style.node_frame = Some(
        egui::Frame::new()
            .inner_margin(Margin::symmetric(7, 6))
            .fill(theme::FOND_NOEUD)
            .stroke(Stroke::new(1.0, theme::BORD_NOEUD))
            .corner_radius(CornerRadius::same(9))
            .shadow(Shadow { offset: [0, 4], blur: 10, spread: 0, color: Color32::from_black_alpha(120) }),
    );
    style.header_frame = Some(
        egui::Frame::new().inner_margin(Margin::symmetric(8, 3)).corner_radius(CornerRadius::same(6)).fill(theme::couleur_categorie("Texture")),
    );
    style.select_style = Some(SelectionStyle {
        margin: Margin::same(3),
        rounding: CornerRadius::same(12),
        fill: Color32::from_rgba_unmultiplied(96, 156, 245, 22),
        stroke: Stroke::new(2.0, theme::ACCENT),
    });
    style.bg_frame = Some(egui::Frame::new().fill(theme::FOND_EDITEUR));
    style.bg_pattern = Some(BackgroundPattern::Grid(Grid::new(vec2(40.0, 40.0), 0.0)));
    style.bg_pattern_stroke = Some(Stroke::new(1.0, theme::GRILLE));
    style
}

/// Identifiant mémoire (egui) du nœud survolé : celui de l'image précédente, lu pour dessiner le
/// contour de survol, et celui de l'image en cours.
fn cle_survol(precedent: bool) -> egui::Id {
    egui::Id::unique(if precedent { "projekt-survol-precedent" } else { "projekt-survol-courant" })
}

/// Zoom animé : la vue demandée par la molette, le pavé tactile ou le cadrage est atteinte en
/// douceur. Toutes les transformations sont dans le repère du graphe (graphe vers écran).
#[derive(Default)]
pub struct AnimationVue {
    /// Vue à atteindre pendant une animation.
    cible: Option<TSTransform>,
    /// Vue donnée à l'éditeur à l'image précédente.
    dernier: Option<TSTransform>,
}

impl AnimationVue {
    /// Démarre une animation : la vue affichée part de `depart` et rejoint `cible` (transition
    /// de zoom en entrant dans un composant ou en en sortant).
    pub fn demarrer(&mut self, depart: TSTransform, cible: TSTransform) {
        self.dernier = Some(borner(depart));
        self.cible = Some(borner(cible));
    }

    /// Vrai pendant qu'une animation est en cours.
    pub fn en_cours(&self) -> bool {
        self.cible.is_some()
    }

    /// Vue à afficher cette image. `voulu` : vue calculée par l'éditeur (glisser, molette),
    /// `imposee` : cadrage demandé par l'application, `entree_zoom` : zoom ou défilement reçu
    /// cette image, `dt` : durée de l'image (secondes).
    pub fn avancer(&mut self, voulu: TSTransform, imposee: Option<TSTransform>, entree_zoom: bool, dt: f32) -> TSTransform {
        let Some(prev) = self.dernier else {
            let v = imposee.map_or(voulu, borner);
            self.dernier = Some(v);
            self.cible = None;
            return v;
        };
        let mut courant = voulu;
        if let Some(i) = imposee {
            self.cible = Some(borner(i));
            courant = prev;
        } else if (voulu.scaling / prev.scaling - 1.0).abs() > 1e-4 {
            if entree_zoom {
                // Le zoom demandé (sur la vue affichée) s'applique à la cible : plusieurs crans
                // de molette s'additionnent au lieu de se perdre dans l'animation.
                let z = voulu * prev.inverse();
                let mut cible = z * self.cible.unwrap_or(prev);
                if cible.scaling < ZOOM_MIN || cible.scaling > ZOOM_MAX {
                    let k = cible.scaling.clamp(ZOOM_MIN, ZOOM_MAX) / cible.scaling;
                    let pivot = z.translation / (1.0 - z.scaling);
                    cible = TSTransform::new(pivot + (cible.translation - pivot) * k, cible.scaling * k);
                }
                self.cible = Some(cible);
                courant = prev;
            } else {
                // Changement de vue sans geste (nouveau niveau) : pas d'animation.
                self.cible = None;
            }
        } else if let Some(c) = self.cible.as_mut() {
            // Glisser pendant l'animation : la cible suit.
            c.translation += voulu.translation - prev.translation;
        }
        if let Some(c) = self.cible {
            let alpha = 1.0 - (-VITESSE_ZOOM * dt.clamp(0.001, 0.1)).exp();
            courant = vers(courant, c, alpha);
            let proche = (courant.scaling / c.scaling).ln().abs() < 0.002 && (courant.translation - c.translation).length() < 0.25;
            if proche {
                courant = c;
                self.cible = None;
            }
        }
        self.dernier = Some(courant);
        courant
    }
}

/// `t` zoomé du facteur `k` autour du point d'écran `centre` (ce point du graphe ne bouge pas).
pub fn zoomer_autour(t: TSTransform, centre: egui::Pos2, k: f32) -> TSTransform {
    TSTransform::new(centre.to_vec2() - (centre.to_vec2() - t.translation) * k, t.scaling * k)
}

fn borner(t: TSTransform) -> TSTransform {
    TSTransform::new(t.translation, t.scaling.clamp(ZOOM_MIN, ZOOM_MAX))
}

/// Avance de la fraction `alpha` de `a` vers `b` : l'échelle de façon géométrique, autour du
/// point de l'écran qui reste fixe (celui du curseur pendant un zoom), sinon en translation.
fn vers(a: TSTransform, b: TSTransform, alpha: f32) -> TSTransform {
    let r = b.scaling / a.scaling;
    let k = r.powf(alpha);
    if (1.0 - r).abs() > 1e-4 {
        let pivot = (b.translation - a.translation * r) / (1.0 - r);
        TSTransform::new(pivot + (a.translation - pivot) * k, a.scaling * k)
    } else {
        TSTransform::new(a.translation + (b.translation - a.translation) * alpha, a.scaling)
    }
}

/// État d'une recherche de nœud : texte saisi et ligne choisie au clavier.
#[derive(Default)]
pub struct Recherche {
    pub texte: String,
    pub index: usize,
}

/// Menu d'ajout avec recherche approximative (libellé, identifiant, catégorie) et navigation
/// au clavier (flèches, Entrée). Renvoie le type de nœud choisi. Les entrées et sorties de
/// composant ne sont proposées que dans un composant (`dans_composant`).
pub fn menu_ajout(ui: &mut egui::Ui, recherche: &mut Recherche, focus: bool, dans_composant: bool) -> Option<String> {
    let r = ui.add(egui::TextEdit::singleline(&mut recherche.texte).hint_text("Rechercher un nœud…").desired_width(240.0));
    if focus {
        r.request_focus();
    }
    if r.changed() {
        recherche.index = 0;
    }
    let trouves = rechercher(&recherche.texte, registry().list().filter(|k| dans_composant || !composant::est_kind_port(&k.id)));
    let (bas, haut, entree) = ui.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
            i.key_pressed(egui::Key::Enter),
        )
    });
    let n = trouves.len();
    if n > 0 {
        if bas {
            recherche.index = (recherche.index + 1) % n;
        }
        if haut {
            recherche.index = (recherche.index + n - 1) % n;
        }
    }
    recherche.index = recherche.index.min(n.saturating_sub(1));
    let clavier = bas || haut;
    let par_categorie = recherche.texte.trim().is_empty();
    let mut choix = None;
    egui::ScrollArea::vertical()
        .max_height(300.0)
        .show(ui, |ui| {
            let mut categorie_courante = "";
            for (i, def) in trouves.iter().enumerate() {
                let couleur = theme::couleur_categorie(theme::categorie(&def.id, &def.categorie));
                if par_categorie && def.categorie != categorie_courante {
                    categorie_courante = &def.categorie;
                    ui.label(
                        egui::RichText::new(&def.categorie)
                            .small()
                            .strong()
                            .color(couleur),
                    );
                }
                let choisi = i == recherche.index;
                let rep = ui.horizontal(|ui| {
                    let (pastille, _) =
                        ui.allocate_exact_size(vec2(8.0, 8.0), egui::Sense::hover());
                    ui.painter().circle_filled(pastille.center(), 3.5, couleur);
                    let rep = ui.selectable_label(choisi, &def.libelle);
                    if !par_categorie {
                        ui.label(
                            egui::RichText::new(&def.categorie)
                                .small()
                                .color(theme::TEXTE_DOUX),
                        );
                    }
                    rep
                });
                if choisi && clavier {
                    rep.inner.scroll_to_me(None);
                }
                if rep.inner.clicked() {
                    choix = Some(def.id.clone());
                }
            }
            if trouves.is_empty() {
                ui.weak("Aucun nœud ne correspond.");
            }
        });
    if choix.is_none() && entree {
        choix = trouves.get(recherche.index).map(|d| d.id.clone());
    }
    choix
}

/// Action demandée par un menu contextuel de l'éditeur, exécutée par l'application (elle seule
/// connaît la sélection, le presse-papiers et les fenêtres).
#[derive(Debug, Clone, PartialEq)]
pub enum Demande {
    /// Le nœud du menu devient la sélection s'il n'en faisait pas partie (avant copier, couper...).
    Selectionner(NodeId),
    Copier,
    Couper,
    Dupliquer,
    Grouper,
    Epingler(NodeId),
    Cadrer(NodeId),
    BasculerSortie(NodeId),
    PleinEcranSortie(NodeId),
    LecteurLecture(NodeId),
    LecteurDebut(NodeId),
    Coller,
    ToutSelectionner,
    Ranger,
    ToutCadrer,
    /// Clic droit sur un fil : menu du fil, ouvert au point `pos` (écran).
    Fil {
        de: (NodeId, String),
        vers: (NodeId, String),
        pos: egui::Pos2,
    },
}

/// Données et sorties de l'affichage d'une image de l'éditeur.
pub struct Vue<'a> {
    pub history: &'a mut History,
    pub moteur: &'a Engine,
    pub apercus: &'a Apercus,
    pub geste: u64,
    pub message: &'a mut Option<String>,
    pub recherche: &'a mut Recherche,
    /// Vue de l'éditeur, du repère du graphe vers l'écran (échelle = zoom affiché).
    pub transform: &'a mut TSTransform,
    pub animation: &'a mut AnimationVue,
    pub ctx: egui::Context,
    /// Vue à imposer à cette image (cadrer la sélection, tout cadrer).
    pub cible: &'a mut Option<TSTransform>,
    pub courbes: &'a HistoriqueCanaux,
    /// Temps du moteur, pour faire défiler les courbes.
    pub temps: f32,
    /// Nœuds sélectionnés en dehors de l'éditeur (Ctrl+A, collage), à mettre en évidence.
    pub surlignes: &'a [NodeId],
    /// Composant affiché (`None` : racine) : les nœuds ajoutés y sont créés.
    pub niveau: Option<NodeId>,
    /// Composant dans lequel entrer (double-clic sur son titre, menu du nœud).
    pub entrer: &'a mut Option<NodeId>,
    /// Aide d'essai (`PROJEKT_ESSAI=1`) : en-têtes affichés cette image, à relever. `None` hors essai.
    pub titres: Option<&'a mut Vec<(NodeId, String, Rect)>>,
    /// Nœud sur lequel un clic vient d'avoir lieu (n'importe où : en-tête, corps, aperçu).
    pub clique: &'a mut Option<NodeId>,
    /// Aide d'essai : cadres entiers des nœuds affichés cette image (repère de l'écran).
    pub cadres: Option<&'a mut Vec<(NodeId, String, Rect)>>,
    /// Actions demandées par les menus contextuels (nœud, fil, fond).
    pub demandes: &'a mut Vec<Demande>,
    /// Nœuds dont l'aperçu est épinglé (pour le libellé du menu).
    pub epingles: &'a std::collections::BTreeSet<NodeId>,
    /// Badge de coût GPU sur chaque nœud (menu Vue).
    pub afficher_couts: bool,
    /// Depuis quand chaque nœud `audio.analyse` capte un périphérique ouvert sans son.
    pub silences: &'a crate::diagnostic_audio::Silences,
}

/// Libellé d'un port : coloré du type, avec le type en infobulle.
fn etiquette_port(ui: &mut egui::Ui, nom: &str, type_: PortType, entree: bool) {
    let texte = egui::RichText::new(nom).color(theme::TEXTE);
    let _ = entree;
    ui.add(egui::Label::new(texte).sense(egui::Sense::hover())).on_hover_text(format!("{} ({})", nom, theme::nom_type(type_)));
}

/// Aspect d'un port : disque plein de la couleur du type, fil de la même couleur.
fn info_port(type_: PortType) -> PinInfo {
    let c = theme::couleur_port(type_);
    PinInfo::circle().with_fill(c).with_wire_color(c).with_stroke(Stroke::new(1.5 * ECHELLE_EDITEUR, theme::FOND_NOEUD))
}

/// Texte à la largeur `largeur`, à la ligne si besoin.
fn texte_fixe(ui: &mut egui::Ui, largeur: f32, texte: egui::RichText) {
    ui.allocate_ui_with_layout(vec2(largeur, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(largeur);
        ui.add(egui::Label::new(texte).wrap());
    });
}

/// Barre de progression et temps d'un Lecteur audio : « 0:12 / 3:45 », l'état en couleur.
fn barre_lecteur(ui: &mut egui::Ui, largeur: f32, position: f32, duree: f32, joue: bool, k: f32) {
    let (zone, _) = ui.allocate_exact_size(vec2(largeur, 16.0 * k), egui::Sense::hover());
    let p = ui.painter();
    let couleur = theme::couleur_categorie("Audio");
    let piste = egui::Rect::from_min_size(
        zone.left_center() + vec2(0.0, -2.0 * k),
        vec2(largeur, 4.0 * k),
    );
    p.rect_filled(piste, 2.0 * k, theme::FOND_CREUX);
    let part = if duree > 0.0 {
        (position / duree).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let rempli = egui::Rect::from_min_size(piste.min, vec2(largeur * part, piste.height()));
    p.rect_filled(
        rempli,
        2.0 * k,
        if joue {
            couleur
        } else {
            couleur.gamma_multiply(0.55)
        },
    );
    p.circle_filled(
        egui::pos2(piste.min.x + largeur * part, piste.center().y),
        4.0 * k,
        if joue {
            theme::TEXTE_ENTETE
        } else {
            theme::TEXTE_DOUX
        },
    );
}

/// Aperçu d'une texture dans un cadre de la taille de la miniature : l'image garde ses
/// proportions (`aspect` = hauteur / largeur) et le reste du cadre est sombre.
fn cadre_apercu(ui: &mut egui::Ui, texture: Option<egui::TextureId>, aspect: Option<f32>, taille: egui::Vec2, k: f32) {
    let (cadre, _) = ui.allocate_exact_size(taille, egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(cadre, 4.0 * k, theme::FOND_CREUX);
    if let Some(t) = texture {
        let interieur = cadre.shrink(2.0 * k);
        let aspect = aspect.filter(|a| a.is_finite() && *a > 0.0).unwrap_or(interieur.height() / interieur.width());
        let (mut l, mut h) = (interieur.width(), interieur.width() * aspect);
        if h > interieur.height() {
            h = interieur.height();
            l = h / aspect;
        }
        let image = Rect::from_center_size(interieur.center(), vec2(l, h));
        p.image(t, image, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
    }
    p.rect_stroke(cadre, 4.0 * k, Stroke::new(k, theme::BORD_NOEUD), egui::StrokeKind::Inside);
}

/// Pastille d'un paramètre lié à un canal : la source et la valeur courante.
fn pastille_modulation(ui: &mut egui::Ui, largeur: f32, texte: &str, valeur: &str, k: f32) {
    egui::Frame::new()
        .fill(theme::MODULATION.gamma_multiply(0.14))
        .stroke(Stroke::new(k, theme::MODULATION.gamma_multiply(0.55)))
        .corner_radius(egui::CornerRadius::same((4.0 * k) as u8))
        .inner_margin(egui::Margin::symmetric((5.0 * k) as i8, (2.0 * k) as i8))
        .show(ui, |ui| {
            let interieur = largeur - 10.0 * k - 2.0 * k;
            ui.set_width(interieur);
            ui.horizontal(|ui| {
                theme::icone_modulation(ui, theme::MODULATION);
                let police = egui::TextStyle::Monospace.resolve(ui.style());
                let l_valeur = if valeur.is_empty() {
                    0.0
                } else {
                    ui.fonts_mut(|f| f.layout_no_wrap(valeur.to_string(), police, theme::TEXTE).size().x) + ui.spacing().item_spacing.x
                };
                // Une seule ligne : la source (coupée au besoin, entière en infobulle) puis la valeur.
                let l_texte = (ui.available_width() - l_valeur).max(10.0);
                ui.allocate_ui_with_layout(vec2(l_texte, 0.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_width(l_texte);
                    ui.add(egui::Label::new(egui::RichText::new(texte).small().color(theme::MODULATION)).truncate()).on_hover_text(texte);
                });
                if !valeur.is_empty() {
                    ui.label(egui::RichText::new(valeur).monospace().color(theme::TEXTE));
                }
            });
        });
}

/// Bandeau rouge d'un nœud en erreur : début du message (le détail est en infobulle).
fn bandeau_erreur(ui: &mut egui::Ui, largeur: f32, erreur: &str, k: f32) {
    let court: String = erreur.lines().take(3).collect::<Vec<_>>().join("\n");
    egui::Frame::new()
        .fill(theme::ERREUR.gamma_multiply(0.22))
        .stroke(Stroke::new(k, theme::ERREUR))
        .corner_radius(egui::CornerRadius::same((4.0 * k) as u8))
        .inner_margin(egui::Margin::symmetric((5.0 * k) as i8, (3.0 * k) as i8))
        .show(ui, |ui| {
            ui.set_width(largeur - 10.0 * k - 2.0 * k);
            ui.label(egui::RichText::new("Erreur").strong().small().color(theme::ERREUR_TEXTE));
            ui.add(egui::Label::new(egui::RichText::new(court).small().color(theme::ERREUR_TEXTE)).wrap());
        });
}

impl Vue<'_> {
    fn essayer(&mut self, cmd: Command) {
        if let Err(e) = appliquer(self.history, cmd, None) {
            *self.message = Some(e);
        }
    }

    fn kind_de(&self, n: NodeId) -> Option<&'static projekt_graph::NodeKindDef> {
        let kind = &self.history.graph().node(n)?.kind;
        registry().get(kind)
    }

    /// Contenu du corps d'un nœud (aperçu, courbes, modulations, erreur), empilé.
    fn corps(&mut self, id: NodeId, ui: &mut egui::Ui) {
        let k = ECHELLE_EDITEUR;
        let mini = MINIATURE * k;
        // Contenu à largeur fixe : le nœud ne dépend plus de la longueur d'un texte.
        ui.set_width(mini.x);
        if self.history.graph().est_composant(id) {
            let g = self.history.graph();
            let interne = g.enfants(Some(id)).filter(|n| !composant::est_kind_port(&n.kind)).count();
            let exposes = g.parametres_exposes(id).len();
            texte_fixe(ui, mini.x, egui::RichText::new(format!("{interne} nœud(s), {exposes} paramètre(s) exposé(s)")).small().color(theme::TEXTE_DOUX));
            let tex = self.apercu_composant(id).and_then(|s| self.apercus.id_miniature(s));
            let aspect = self.apercu_composant(id).and_then(|s| self.moteur.taille(s)).map(|(l, h)| h as f32 / l.max(1) as f32);
            cadre_apercu(ui, tex, aspect, mini, k);
            return;
        }
        let courbes = self.courbes.series(id);
        if courbes.is_empty() {
            if let Some(v) = self.moteur.valeur(id) {
                ui.monospace(theme::format_valeur(v));
            }
        } else {
            courbes::dessiner(ui, vec2(mini.x, 46.0 * k), courbes, self.temps, k);
        }
        let veut_image = self
            .kind_de(id)
            .is_some_and(|k| k.sorties.iter().any(|p| p.type_ == PortType::Texture) || k.id == "sortie.ecran");
        if veut_image {
            let aspect = self.moteur.taille(id).map(|(l, h)| h as f32 / l.max(1) as f32);
            cadre_apercu(ui, self.apercus.id_miniature(id), aspect, mini, k);
        }
        let kind = self.kind_de(id);
        if kind.is_some_and(|d| d.id == "audio.lecteur") {
            let canal = |nom: &str| {
                self.moteur
                    .canaux(id)
                    .iter()
                    .find(|(n, _)| n == nom)
                    .map_or(0.0, |(_, v)| *v)
            };
            barre_lecteur(
                ui,
                mini.x,
                canal("position"),
                canal("duree"),
                canal("playing") > 0.5,
                k,
            );
            let (pos, dur) = (canal("position"), canal("duree"));
            let temps = |s: f32| format!("{}:{:02}", (s as u32) / 60, (s as u32) % 60);
            texte_fixe(
                ui,
                mini.x,
                egui::RichText::new(format!(
                    "{} {} / {}",
                    if canal("playing") > 0.5 {
                        "Lecture"
                    } else {
                        "Pause"
                    },
                    temps(pos),
                    temps(dur)
                ))
                .small()
                .color(theme::TEXTE_DOUX),
            );
        }
        if let Some(i) = self.moteur.info(id) {
            texte_fixe(ui, mini.x, egui::RichText::new(i).small().color(theme::TEXTE_DOUX));
        }
        // Source Périphérique d'une analyse audio : vumètre du niveau capté, alerte sans son.
        if kind.is_some_and(|d| d.id == "audio.analyse")
            && self.history.graph().node(id).is_some_and(|n| !crate::diagnostic_audio::mode_fichier(n.params.get("source")))
            && !self.moteur.canaux(id).is_empty()
        {
            let niveau = self.moteur.canaux(id).iter().find(|(n, _)| n == "niveau").map_or(0.0, |(_, v)| *v);
            crate::diagnostic_audio::vumetre(ui, mini.x, niveau, 6.0 * k);
            if self.silences.alerte(id, Instant::now()) {
                let device = match self.history.graph().node(id).and_then(|n| n.params.get("device")) {
                    Some(ParamValue::Texte(t)) => t.clone(),
                    _ => String::new(),
                };
                let message = crate::diagnostic_audio::message_alerte(&device);
                texte_fixe(ui, mini.x, egui::RichText::new(message).small().color(theme::AVERTISSEMENT));
            }
        }
        // Pastille de modulation : « param <- Source.canal » et valeur courante animée.
        if let Some(n) = self.history.graph().node(id) {
            for (param, l) in &n.liaisons {
                let valeur = self.moteur.valeur_liee(id, param).map(crate::liaison::texte_valeur).unwrap_or_default();
                let texte = crate::liaison::resume(self.history.graph(), param, l);
                pastille_modulation(ui, mini.x, &texte, &valeur, k);
            }
        }
        if let Some(e) = self.moteur.avertissement(id) {
            texte_fixe(ui, mini.x, egui::RichText::new(format!("Avertissement : {e}")).small().color(theme::AVERTISSEMENT));
        }
        if let Some(e) = self.moteur.erreur(id) {
            bandeau_erreur(ui, mini.x, e, k);
        }
        if self.afficher_couts
            && let Some(d) = self.moteur.cout_gpu(id)
        {
            let ms = d.as_secs_f32() * 1000.0;
            let part = crate::performance::part_budget(ms);
            ui.label(
                egui::RichText::new(format!("GPU {}", crate::performance::texte_ms(ms)))
                    .small()
                    .monospace()
                    .color(crate::performance::couleur_part(part)),
            )
            .on_hover_text(format!(
                "Temps GPU mesuré au dernier recalcul du nœud : {:.0} % du budget d'une image à 60 i/s",
                part * 100.0
            ));
        }
    }

    /// Nœud calculé montré par un composant : la source de sa première sortie Texture.
    fn apercu_composant(&self, c: NodeId) -> Option<NodeId> {
        apercu_de_composant(self.history.graph(), c)
    }
}

impl SnarlViewer<NodeId> for Vue<'_> {
    fn title(&mut self, node: &NodeId) -> String {
        self.history.graph().node(*node).map(|n| n.nom.clone()).unwrap_or_else(|| "?".into())
    }

    fn show_header(&mut self, node: SNode, _inputs: &[InPin], _outputs: &[OutPin], ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        let id = snarl[node];
        let est_composant = self.history.graph().est_composant(id);
        let titre = self.title(&id);
        let nom_essai = self.titres.is_some().then(|| titre.clone());
        // L'entête occupe toute la largeur du nœud (largeur connue de l'image précédente).
        let largeur = ui.available_width();
        if largeur.is_finite() && largeur > 0.0 && largeur < 4000.0 {
            ui.set_min_width(largeur);
        }
        if est_composant {
            theme::icone_composant(ui, theme::TEXTE_ENTETE);
        }
        let texte = if est_composant {
            egui::RichText::new(titre).strong().color(theme::TEXTE_ENTETE)
        } else {
            egui::RichText::new(titre).color(theme::TEXTE_ENTETE)
        };
        // Titre sur une ligne ; un titre très long est coupé plutôt que d'élargir le nœud.
        let maximum = MINIATURE.x * ECHELLE_EDITEUR * 1.4;
        let r = ui.scope(|ui| {
            ui.set_max_width(maximum);
            ui.add(egui::Label::new(texte).sense(egui::Sense::hover()).truncate())
        });
        let r = r.inner;
        if let (Some(titres), Some(nom)) = (self.titres.as_mut(), nom_essai) {
            // Le rectangle de la réponse est dans le repère du calque du nœud (zoom et cadrage de
            // l'éditeur) : on le ramène au repère de l'écran, comme les positions de la souris.
            let ecran = ui.ctx().layer_transform_to_global(r.layer_id).map_or(r.rect, |t| t * r.rect);
            titres.push((id, nom, ecran));
        }
        let r = match self.moteur.erreur(id) {
            Some(e) => r.on_hover_text(egui::RichText::new(format!("Erreur : {e}")).color(theme::ERREUR_TEXTE)),
            None => r,
        };
        if est_composant {
            // Le titre ne capte pas les clics (sinon Maj+clic ne sélectionnerait pas le nœud) :
            // le double-clic est lu sur la souris.
            let r = r.on_hover_text("Double-clic : entrer dans le composant");
            if r.hovered() && ui.ctx().input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary)) {
                *self.entrer = Some(id);
            }
        }
    }

    fn node_frame(
        &mut self,
        default: egui::Frame,
        node: SNode,
        _inputs: &[InPin],
        _outputs: &[OutPin],
        snarl: &Snarl<NodeId>,
    ) -> egui::Frame {
        let id = snarl[node];
        let k = ECHELLE_EDITEUR;
        let survole = self.ctx.data(|d| d.get_temp::<Option<u64>>(cle_survol(true))).flatten() == Some(id.0);
        if self.moteur.erreur(id).is_some() {
            default.stroke(Stroke::new(2.0 * k, theme::ERREUR)).fill(theme::ERREUR_FOND)
        } else if self.surlignes.contains(&id) {
            default.stroke(Stroke::new(2.0 * k, theme::ACCENT))
        } else if survole {
            default.stroke(Stroke::new(1.5 * k, theme::ACCENT.gamma_multiply(0.75)))
        } else {
            default
        }
    }

    fn header_frame(
        &mut self,
        default: egui::Frame,
        node: SNode,
        _inputs: &[InPin],
        _outputs: &[OutPin],
        snarl: &Snarl<NodeId>,
    ) -> egui::Frame {
        let id = snarl[node];
        if self.moteur.erreur(id).is_some() {
            return default.fill(theme::ERREUR);
        }
        let categorie = self.kind_de(id).map_or("Texture", |d| theme::categorie(&d.id, &d.categorie));
        default.fill(theme::couleur_categorie(categorie))
    }

    fn has_on_hover_popup(&mut self, node: &NodeId) -> bool {
        self.moteur.erreur(*node).is_some()
    }

    fn show_on_hover_popup(&mut self, node: SNode, _i: &[InPin], _o: &[OutPin], ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        if let Some(e) = self.moteur.erreur(snarl[node]) {
            ui.set_max_width(420.0);
            ui.label(egui::RichText::new("Ce nœud est en erreur").strong().color(theme::ERREUR_TEXTE));
            ui.add(egui::Label::new(egui::RichText::new(e).monospace()).wrap());
        }
    }

    fn final_node_rect(&mut self, node: SNode, rect: Rect, ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        // Survol : le curseur est dans le repère de l'écran, le rectangle dans celui du calque.
        let global = ui.ctx().layer_transform_to_global(ui.layer_id()).map_or(rect, |t| t * rect);
        let id = snarl[node];
        let curseur = ui.ctx().input(|i| i.pointer.hover_pos());
        if curseur.is_some_and(|p| global.contains(p)) {
            ui.ctx().data_mut(|d| d.insert_temp(cle_survol(false), Some(id.0)));
            // Un clic n'importe où sur le nœud (et pas sur une fenêtre, un menu ou un panneau flottant par-dessus).
            let dessus = curseur.and_then(|p| ui.ctx().layer_id_at(p)).is_some_and(|l| l.order == egui::Order::Background);
            if dessus && ui.ctx().input(|i| i.pointer.primary_clicked()) {
                *self.clique = Some(id);
            }
        }
        if let Some(cadres) = self.cadres.as_mut() {
            let nom = self.history.graph().node(id).map(|n| n.nom.clone()).unwrap_or_default();
            cadres.push((id, nom, global));
        }
    }

    fn inputs(&mut self, node: &NodeId) -> usize {
        self.history.graph().entrees_de(*node).len()
    }

    fn outputs(&mut self, node: &NodeId) -> usize {
        self.history.graph().sorties_de(*node).len()
    }

    fn show_input(&mut self, pin: &InPin, ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) -> impl egui_snarl::ui::SnarlPin + 'static {
        let def = self.history.graph().entrees_de(snarl[pin.id.node]).into_iter().nth(pin.id.input);
        match def {
            Some(p) => {
                let nom = if p.optionnel { format!("{} (opt.)", p.nom) } else { p.nom.clone() };
                etiquette_port(ui, &nom, p.type_, true);
                info_port(p.type_)
            }
            None => PinInfo::circle(),
        }
    }

    fn show_output(&mut self, pin: &OutPin, ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) -> impl egui_snarl::ui::SnarlPin + 'static {
        let def = self.history.graph().sorties_de(snarl[pin.id.node]).into_iter().nth(pin.id.output);
        match def {
            Some(p) => {
                etiquette_port(ui, &p.nom, p.type_, false);
                info_port(p.type_)
            }
            None => PinInfo::circle(),
        }
    }

    fn has_body(&mut self, node: &NodeId) -> bool {
        self.kind_de(*node).is_some_and(|k| {
            k.sorties.iter().any(|p| p.type_ == PortType::Texture) || k.id == "sortie.ecran" || k.sorties.iter().any(|p| p.type_ == PortType::Canaux)
        }) || self.history.graph().est_composant(*node)
            || self.moteur.erreur(*node).is_some()
            || self.history.graph().node(*node).is_some_and(|n| !n.liaisons.is_empty())
    }

    fn show_body(&mut self, node: SNode, _inputs: &[InPin], _outputs: &[OutPin], ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        // Le corps est posé de gauche à droite par egui-snarl : on empile son contenu.
        let id = snarl[node];
        ui.vertical(|ui| self.corps(id, ui));
    }

    fn has_graph_menu(&mut self, _pos: egui::Pos2, _snarl: &mut Snarl<NodeId>) -> bool {
        true
    }

    fn show_graph_menu(&mut self, pos: egui::Pos2, ui: &mut egui::Ui, _snarl: &mut Snarl<NodeId>) {
        // Position donnée dans le repère de l'éditeur : retour au repère du graphe.
        let pos = (pos.to_vec2() / ECHELLE_EDITEUR).to_pos2();
        ui.label("Ajouter un nœud");
        if let Some(kind) = menu_ajout(ui, self.recherche, true, self.niveau.is_some()) {
            match self.history.graph().commande_ajouter(&kind, [pos.x, pos.y], self.niveau) {
                Ok(cmd) => self.essayer(cmd),
                Err(e) => *self.message = Some(e.to_string()),
            }
            self.recherche.texte.clear();
            ui.close();
        }
        ui.separator();
        for (texte, genre, taille) in [
            ("Ajouter une note", GenreCommentaire::Note, [220.0, 120.0]),
            ("Ajouter un cadre", GenreCommentaire::Cadre, [420.0, 280.0]),
        ] {
            if ui
                .button(texte)
                .on_hover_text("Annotation libre dans l'éditeur (double-clic pour la modifier)")
                .clicked()
            {
                let mut commentaire = Commentaire::nouveau(genre, [pos.x, pos.y], taille);
                commentaire.parent = self.niveau;
                self.essayer(Command::AddComment { commentaire });
                ui.close();
            }
        }
        ui.separator();
        for (texte, aide, d) in [
            (
                "Coller  (Ctrl+V)",
                "Colle les nœuds du presse-papiers",
                Demande::Coller,
            ),
            (
                "Tout sélectionner  (Ctrl+A)",
                "Sélectionne tous les nœuds du niveau",
                Demande::ToutSelectionner,
            ),
            (
                "Ranger les nœuds  (Ctrl+R)",
                "Range de gauche à droite",
                Demande::Ranger,
            ),
            (
                "Tout cadrer  (Accueil)",
                "Ajuste la vue à tous les nœuds",
                Demande::ToutCadrer,
            ),
        ] {
            if ui.button(texte).on_hover_text(aide).clicked() {
                self.demandes.push(d);
                ui.close();
            }
        }
    }

    fn has_node_menu(&mut self, _node: &NodeId) -> bool {
        true
    }

    fn show_node_menu(&mut self, node: SNode, _i: &[InPin], _o: &[OutPin], ui: &mut egui::Ui, snarl: &mut Snarl<NodeId>) {
        let id = snarl[node];
        let kind = self
            .history
            .graph()
            .node(id)
            .map(|n| n.kind.clone())
            .unwrap_or_default();
        let a_texture = registry()
            .get(&kind)
            .is_some_and(|k| k.sorties.iter().any(|p| p.type_ == PortType::Texture));
        let item = |ui: &mut egui::Ui,
                    texte: &str,
                    aide: &str,
                    demandes: &mut Vec<Demande>,
                    d: Vec<Demande>| {
            if ui.button(texte).on_hover_text(aide).clicked() {
                demandes.extend(d);
                ui.close();
            }
        };
        if self.history.graph().est_composant(id) {
            if ui
                .button("Entrer dans le composant")
                .on_hover_text("Double-clic sur le titre")
                .clicked()
            {
                *self.entrer = Some(id);
                ui.close();
            }
            if ui
                .button("Dégrouper  (Ctrl+Maj+G)")
                .on_hover_text("Remplace le composant par son contenu")
                .clicked()
            {
                self.essayer(Command::Ungroup { composant: id });
                ui.close();
            }
            ui.separator();
        }
        if kind == "sortie.ecran" {
            item(
                ui,
                "Ouvrir / fermer la fenêtre",
                "Fenêtre de sortie projecteur",
                self.demandes,
                vec![Demande::BasculerSortie(id)],
            );
            item(
                ui,
                "Plein écran  (F11)",
                "Affiche la sortie en plein écran",
                self.demandes,
                vec![Demande::PleinEcranSortie(id)],
            );
            ui.separator();
        }
        if kind == "audio.lecteur" {
            item(
                ui,
                "Lecture / pause",
                "Lance ou suspend le fichier audio",
                self.demandes,
                vec![Demande::LecteurLecture(id)],
            );
            item(
                ui,
                "Revenir au début",
                "Position 0 du fichier",
                self.demandes,
                vec![Demande::LecteurDebut(id)],
            );
            ui.separator();
        }
        item(
            ui,
            "Copier  (Ctrl+C)",
            "Copie les nœuds sélectionnés",
            self.demandes,
            vec![Demande::Selectionner(id), Demande::Copier],
        );
        item(
            ui,
            "Couper  (Ctrl+X)",
            "Copie puis supprime",
            self.demandes,
            vec![Demande::Selectionner(id), Demande::Couper],
        );
        item(
            ui,
            "Dupliquer  (Ctrl+D)",
            "Copie décalée, liens internes conservés",
            self.demandes,
            vec![Demande::Selectionner(id), Demande::Dupliquer],
        );
        item(
            ui,
            "Grouper en composant  (Ctrl+G)",
            "Regroupe la sélection en un composant réutilisable",
            self.demandes,
            vec![Demande::Selectionner(id), Demande::Grouper],
        );
        ui.separator();
        if a_texture {
            let epingle = self.epingles.contains(&id);
            item(
                ui,
                if epingle {
                    "Libérer l'aperçu"
                } else {
                    "Épingler l'aperçu"
                },
                "Un aperçu épinglé reste animé dans tous les modes d'aperçu",
                self.demandes,
                vec![Demande::Epingler(id)],
            );
        }
        item(
            ui,
            "Cadrer sur ce nœud  (F)",
            "Centre la vue sur le nœud",
            self.demandes,
            vec![Demande::Cadrer(id)],
        );
        if ui
            .button("Délier toutes les entrées")
            .on_hover_text("Retire les fils qui arrivent sur ce nœud")
            .clicked()
        {
            let liens: Vec<_> = self
                .history
                .graph()
                .links()
                .filter(|l| l.to.node == id)
                .cloned()
                .collect();
            self.essayer(Command::Batch(
                liens.iter().map(sync::commande_delier).collect(),
            ));
            ui.close();
        }
        ui.separator();
        if ui
            .button(egui::RichText::new("Supprimer  (Suppr)").color(theme::ERREUR_TEXTE))
            .on_hover_text("Supprime le nœud et ses fils")
            .clicked()
        {
            self.essayer(Command::RemoveNode { node: id });
            ui.close();
        }
    }

    fn connect(&mut self, from: &OutPin, to: &InPin, snarl: &mut Snarl<NodeId>) {
        let (a, b) = (snarl[from.id.node], snarl[to.id.node]);
        let g = self.history.graph();
        let (Some(po), Some(pi)) = (sync::nom_sortie(g, a, from.id.output), sync::nom_entree(g, b, to.id.input)) else {
            return;
        };
        let cmd = sync::commande_relier(g, (a, &po), (b, &pi));
        self.essayer(cmd);
    }

    fn disconnect(&mut self, from: &OutPin, to: &InPin, snarl: &mut Snarl<NodeId>) {
        let (a, b) = (snarl[from.id.node], snarl[to.id.node]);
        let g = self.history.graph();
        let (Some(po), Some(pi)) = (sync::nom_sortie(g, a, from.id.output), sync::nom_entree(g, b, to.id.input)) else {
            return;
        };
        // Clic droit sur un fil : egui-snarl le délie aussitôt ; on ouvre à la place le menu du fil.
        let (clic_droit, pos) = self.ctx.input(|i| {
            (
                i.pointer.button_clicked(egui::PointerButton::Secondary),
                i.pointer.interact_pos(),
            )
        });
        if clic_droit && let Some(pos) = pos {
            self.demandes.push(Demande::Fil {
                de: (a, po),
                vers: (b, pi),
                pos,
            });
            return;
        }
        self.essayer(Command::Disconnect {
            from: (a, po),
            to: (b, pi),
        });
    }

    fn drop_inputs(&mut self, pin: &InPin, snarl: &mut Snarl<NodeId>) {
        let n = snarl[pin.id.node];
        if let Some(port) = sync::nom_entree(self.history.graph(), n, pin.id.input) {
            let cmd = sync::commande_vider_entree(self.history.graph(), n, &port);
            self.essayer(cmd);
        }
    }

    fn drop_outputs(&mut self, pin: &OutPin, snarl: &mut Snarl<NodeId>) {
        let n = snarl[pin.id.node];
        if let Some(port) = sync::nom_sortie(self.history.graph(), n, pin.id.output) {
            let cmd = sync::commande_vider_sortie(self.history.graph(), n, &port);
            self.essayer(cmd);
        }
    }

    fn current_transform(&mut self, to_global: &mut TSTransform, _snarl: &mut Snarl<NodeId>) {
        // L'éditeur travaille à l'échelle ECHELLE_EDITEUR : on lui parle dans son repère et on
        // expose à l'application la vue du repère du graphe.
        let k = ECHELLE_EDITEUR;
        // Survol : l'image qui s'achève devient « précédente » (lue pour le contour), la
        // suivante repart de zéro ; les nœuds survolés la renseignent dans `final_node_rect`.
        self.ctx.data_mut(|d| {
            let courant = d.get_temp::<Option<u64>>(cle_survol(false)).flatten();
            d.insert_temp(cle_survol(true), courant);
            d.insert_temp::<Option<u64>>(cle_survol(false), None);
        });
        let voulu = TSTransform::new(to_global.translation, to_global.scaling * k);
        let (entree_zoom, dt) = self.ctx.input(|i| (i.zoom_delta() != 1.0 || i.smooth_scroll_delta != vec2(0.0, 0.0), i.stable_dt));
        let vue = self.animation.avancer(voulu, self.cible.take(), entree_zoom, dt);
        *self.transform = vue;
        *to_global = TSTransform::new(vue.translation, vue.scaling / k);
    }
}

#[cfg(test)]
mod tests_animation {
    use super::*;

    fn pos(t: TSTransform, p: egui::Pos2) -> egui::Pos2 {
        t * p
    }

    #[test]
    fn la_premiere_vue_est_acceptee_telle_quelle() {
        let mut a = AnimationVue::default();
        let v = TSTransform::new(vec2(10.0, 20.0), 1.0);
        assert_eq!(a.avancer(v, None, false, 0.016), v);
        assert!(!a.en_cours());
    }

    #[test]
    fn un_zoom_a_la_molette_est_anime_et_garde_le_point_sous_le_curseur() {
        let mut a = AnimationVue::default();
        let depart = TSTransform::new(vec2(100.0, 50.0), 1.0);
        a.avancer(depart, None, false, 0.016);
        // Zoom x2 autour du curseur (400, 300), comme le fait la scène d'egui.
        let curseur = egui::pos2(400.0, 300.0);
        let sous = depart.inverse() * curseur;
        let voulu = depart * TSTransform::from_translation(sous.to_vec2()) * TSTransform::from_scaling(2.0) * TSTransform::from_translation(-sous.to_vec2());
        let premiere = a.avancer(voulu, None, true, 0.016);
        assert!(a.en_cours(), "le zoom est animé");
        assert!(premiere.scaling > 1.0 && premiere.scaling < 2.0, "la vue affichée est en chemin : {}", premiere.scaling);
        // Le point du graphe sous le curseur reste sous le curseur pendant toute l'animation.
        assert!((pos(premiere, sous) - curseur).length() < 0.05);
        let mut courant = premiere;
        for _ in 0..200 {
            courant = a.avancer(courant, None, false, 0.016);
            assert!((pos(courant, sous) - curseur).length() < 0.05);
        }
        assert!(!a.en_cours());
        assert!((courant.scaling - 2.0).abs() < 1e-3);
    }

    #[test]
    fn des_crans_successifs_s_additionnent_et_le_zoom_reste_borne() {
        let mut a = AnimationVue::default();
        let mut vue = TSTransform::new(vec2(0.0, 0.0), 1.0);
        a.avancer(vue, None, false, 0.016);
        let curseur = egui::pos2(300.0, 200.0);
        for _ in 0..30 {
            let sous = vue.inverse() * curseur;
            let voulu = vue * TSTransform::from_translation(sous.to_vec2()) * TSTransform::from_scaling(1.5) * TSTransform::from_translation(-sous.to_vec2());
            vue = a.avancer(voulu, None, true, 0.016);
            assert!(vue.scaling <= ZOOM_MAX + 1e-3);
        }
        for _ in 0..300 {
            vue = a.avancer(vue, None, false, 0.016);
        }
        assert!((vue.scaling - ZOOM_MAX).abs() < 1e-3, "{}", vue.scaling);
    }

    #[test]
    fn un_cadrage_impose_est_anime_vers_la_cible_bornee() {
        let mut a = AnimationVue::default();
        let depart = TSTransform::new(vec2(0.0, 0.0), 1.0);
        a.avancer(depart, None, false, 0.016);
        let cible = TSTransform::new(vec2(200.0, 100.0), 0.01);
        let mut courant = a.avancer(depart, Some(cible), false, 0.016);
        assert!(a.en_cours());
        for _ in 0..400 {
            courant = a.avancer(courant, None, false, 0.016);
        }
        assert!((courant.scaling - ZOOM_MIN).abs() < 1e-3);
        assert!(!a.en_cours());
    }

    #[test]
    fn le_glisser_n_est_pas_retarde() {
        let mut a = AnimationVue::default();
        let depart = TSTransform::new(vec2(0.0, 0.0), 1.0);
        a.avancer(depart, None, false, 0.016);
        let glisse = TSTransform::new(vec2(30.0, -10.0), 1.0);
        assert_eq!(a.avancer(glisse, None, false, 0.016), glisse);
    }
}
