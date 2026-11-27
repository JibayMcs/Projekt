//! Notes et cadres de l'éditeur : affichage par-dessus le graphe, déplacement, redimensionnement
//! et édition. Chaque modification est une `Command` appliquée par l'`History` ; un cadre
//! déplacé emmène avec lui, dans le même lot, les nœuds qu'il regroupe.

use egui::{Align2, Color32, FontId, Id, LayerId, Order, Rect, Sense, Stroke, StrokeKind, emath::TSTransform, pos2, vec2};
use projekt_graph::{Command, CommentId, Commentaire, GenreCommentaire, History, NodeId};

use crate::sync::{self, appliquer};

/// Commentaire en cours d'édition (modifié ici, appliqué d'un bloc par « Appliquer »).
pub struct Edition {
    pub id: CommentId,
    pub genre: GenreCommentaire,
    pub titre: String,
    pub texte: String,
    pub couleur: [u8; 4],
}

#[derive(Default)]
pub struct EtatCommentaires {
    pub edition: Option<Edition>,
    /// Cadre en cours de déplacement et nœuds qu'il emmène (fixés au début du geste).
    glisse: Option<(CommentId, Vec<NodeId>)>,
}

impl EtatCommentaires {
    pub fn editer(&mut self, c: &Commentaire) {
        self.edition = Some(Edition { id: c.id, genre: c.genre, titre: c.titre.clone(), texte: c.texte.clone(), couleur: c.couleur });
    }
}

const PALETTE: [[u8; 4]; 7] = [
    [250, 220, 90, 255],
    [240, 150, 60, 255],
    [230, 90, 90, 255],
    [190, 120, 240, 255],
    [90, 150, 240, 255],
    [90, 200, 120, 255],
    [160, 160, 170, 255],
];

const HAUTEUR_TITRE: f32 = 24.0;
const POIGNEE: f32 = 16.0;

fn couleur(c: [u8; 4], alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], ((c[3] as u16 * alpha as u16) / 255) as u8)
}

enum Action {
    Debut(CommentId),
    Deplacer(CommentId, [f32; 2]),
    Fin,
    Redimensionner(CommentId, [f32; 2]),
    Editer(CommentId),
    Supprimer(CommentId),
}

/// Affiche les commentaires du graphe dans la zone de l'éditeur et applique les gestes.
/// Renvoie les messages d'erreur à signaler.
/// Seuls ceux du composant affiché (`niveau`, `None` : racine) sont montrés.
#[allow(clippy::too_many_arguments)]
pub fn afficher(
    ctx: &egui::Context,
    zone: Rect,
    to_global: TSTransform,
    h: &mut History,
    etat: &mut EtatCommentaires,
    geste: u64,
    niveau: Option<projekt_graph::NodeId>,
) -> Vec<String> {
    let echelle = to_global.scaling;
    let mut actions: Vec<Action> = vec![];
    let commentaires: Vec<Commentaire> = h.graph().commentaires().filter(|c| c.parent == niveau).cloned().collect();
    for c in &commentaires {
        let r = to_global * Rect::from_min_size(pos2(c.position[0], c.position[1]), vec2(c.taille[0], c.taille[1]));
        if !r.intersects(zone) {
            continue;
        }
        let police = FontId::proportional((13.0 * echelle).clamp(5.0, 48.0));
        let note = c.genre == GenreCommentaire::Note;
        let id = Id::NULL.with(("commentaire", c.id.0));
        if !note {
            // Fond du cadre (translucide : les nœuds restent lisibles dessous).
            let p = ctx.layer_painter(LayerId::new(Order::Middle, id.with("fond"))).with_clip_rect(zone);
            p.rect(r, 6.0 * echelle, couleur(c.couleur, 28), Stroke::new(1.5, couleur(c.couleur, 170)), StrokeKind::Inside);
        }
        // Zone interactive : bandeau de titre d'un cadre, ou toute la note.
        let haut = if note { r.height() } else { (HAUTEUR_TITRE * echelle).min(r.height()) };
        let reponse = egui::Area::new(id).order(Order::Middle).fixed_pos(r.min).constrain(false).show(ctx, |ui| {
            ui.set_clip_rect(zone);
            let (rect, rep) = ui.allocate_exact_size(vec2(r.width(), haut), Sense::click_and_drag());
            let p = ui.painter();
            if note {
                p.rect(rect, 4.0 * echelle, couleur(c.couleur, 215), Stroke::new(1.0, Color32::from_black_alpha(120)), StrokeKind::Inside);
                let marge = 6.0 * echelle;
                let texte = if c.texte.is_empty() { "Note vide (double-clic pour écrire)" } else { &c.texte };
                let galerie = p.layout(texte.to_string(), police.clone(), Color32::from_gray(25), (rect.width() - 2.0 * marge).max(10.0));
                p.with_clip_rect(rect.shrink(1.0)).galley(rect.min + vec2(marge, marge), galerie, Color32::from_gray(25));
            } else {
                p.rect_filled(rect, 6.0 * echelle, couleur(c.couleur, 110));
                p.text(rect.left_center() + vec2(8.0 * echelle, 0.0), Align2::LEFT_CENTER, &c.titre, police.clone(), Color32::WHITE);
            }
            rep
        });
        let rep = reponse.inner;
        if rep.drag_started() {
            actions.push(Action::Debut(c.id));
        }
        if rep.dragged() {
            let d = rep.drag_delta() / echelle;
            actions.push(Action::Deplacer(c.id, [d.x, d.y]));
        }
        if rep.drag_stopped() {
            actions.push(Action::Fin);
        }
        if rep.double_clicked() {
            actions.push(Action::Editer(c.id));
        }
        rep.context_menu(|ui| {
            if ui.button("Modifier…").clicked() {
                actions.push(Action::Editer(c.id));
                ui.close();
            }
            if ui.button("Supprimer").clicked() {
                actions.push(Action::Supprimer(c.id));
                ui.close();
            }
        });
        // Poignée de redimensionnement, en bas à droite.
        let taille = (POIGNEE * echelle).clamp(8.0, 40.0);
        let poignee = egui::Area::new(id.with("poignee")).order(Order::Middle).fixed_pos(r.max - vec2(taille, taille)).constrain(false).show(ctx, |ui| {
            ui.set_clip_rect(zone);
            let (rect, rep) = ui.allocate_exact_size(vec2(taille, taille), Sense::drag());
            let t = rect.shrink(3.0);
            ui.painter().line_segment([t.right_top(), t.left_bottom()], Stroke::new(1.5, couleur(c.couleur, 220)));
            ui.painter().line_segment([t.right_center() + vec2(0.0, 2.0), t.center_bottom()], Stroke::new(1.5, couleur(c.couleur, 220)));
            rep.on_hover_cursor(egui::CursorIcon::ResizeNwSe)
        });
        if poignee.inner.dragged() {
            let d = poignee.inner.drag_delta() / echelle;
            actions.push(Action::Redimensionner(c.id, [d.x, d.y]));
        }
    }

    let mut erreurs = vec![];
    for a in actions {
        let r = match a {
            Action::Debut(id) => {
                let noeuds = h
                    .graph()
                    .commentaire(id)
                    .filter(|c| c.genre == GenreCommentaire::Cadre)
                    .map(|c| sync::noeuds_dans_cadre(h.graph(), c))
                    .unwrap_or_default();
                etat.glisse = Some((id, noeuds));
                Ok(None)
            }
            Action::Fin => {
                etat.glisse = None;
                Ok(None)
            }
            Action::Deplacer(id, d) => {
                let noeuds = etat.glisse.as_ref().filter(|(g, _)| *g == id).map(|(_, n)| n.clone()).unwrap_or_default();
                match sync::commande_deplacer_cadre(h.graph(), id, &noeuds, d) {
                    Some(cmd) => appliquer(h, cmd, Some(&format!("commentaire:{}:{geste}", id.0))),
                    None => Ok(None),
                }
            }
            Action::Redimensionner(id, d) => match h.graph().commentaire(id).cloned() {
                Some(mut c) => {
                    c.taille = [(c.taille[0] + d[0]).max(80.0), (c.taille[1] + d[1]).max(40.0)];
                    appliquer(h, Command::UpdateComment { commentaire: c }, Some(&format!("taille:{}:{geste}", id.0)))
                }
                None => Ok(None),
            },
            Action::Editer(id) => {
                if let Some(c) = h.graph().commentaire(id) {
                    etat.editer(c);
                }
                Ok(None)
            }
            Action::Supprimer(id) => appliquer(h, Command::RemoveComment { id }, None),
        };
        if let Err(e) = r {
            erreurs.push(e);
        }
    }
    erreurs
}

/// Fenêtre d'édition d'une note ou d'un cadre : tout est appliqué d'un coup (une annulation).
pub fn fenetre_edition(ctx: &egui::Context, h: &mut History, etat: &mut EtatCommentaires) -> Vec<String> {
    let Some(e) = &mut etat.edition else { return vec![] };
    let (mut appliquer_, mut annuler, mut supprimer) = (false, false, false);
    let titre = if e.genre == GenreCommentaire::Note { "Modifier la note" } else { "Modifier le cadre" };
    egui::Window::new(titre).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        if e.genre == GenreCommentaire::Cadre {
            ui.label("Nom du cadre");
            let r = ui.add(egui::TextEdit::singleline(&mut e.titre).desired_width(320.0));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                appliquer_ = true;
            }
        } else {
            ui.label("Texte de la note");
            ui.add(egui::TextEdit::multiline(&mut e.texte).desired_width(320.0).desired_rows(5));
        }
        ui.label("Couleur");
        ui.horizontal(|ui| {
            for c in PALETTE {
                let (r, rep) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                ui.painter().rect_filled(r, 3.0, couleur(c, 255));
                if e.couleur == c {
                    ui.painter().rect_stroke(r, 3.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
                }
                if rep.clicked() {
                    e.couleur = c;
                }
            }
            let mut c = Color32::from_rgba_unmultiplied(e.couleur[0], e.couleur[1], e.couleur[2], e.couleur[3]);
            if ui.color_edit_button_srgba(&mut c).changed() {
                e.couleur = c.to_srgba_unmultiplied();
            }
        });
        ui.horizontal(|ui| {
            appliquer_ |= ui.button("Appliquer").clicked();
            annuler = ui.button("Annuler").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
            supprimer = ui.button("Supprimer").clicked();
        });
    });
    let mut erreurs = vec![];
    let Some(e) = etat.edition.as_ref() else { return erreurs };
    let id = e.id;
    let resultat = if supprimer {
        Some(appliquer(h, Command::RemoveComment { id }, None))
    } else if appliquer_ {
        h.graph().commentaire(id).cloned().map(|mut c| {
            c.titre = if e.genre == GenreCommentaire::Cadre && e.titre.trim().is_empty() { c.titre.clone() } else { e.titre.clone() };
            c.texte = e.texte.clone();
            c.couleur = e.couleur;
            appliquer(h, Command::UpdateComment { commentaire: c }, None)
        })
    } else {
        None
    };
    if supprimer || appliquer_ || annuler {
        etat.edition = None;
    }
    if let Some(Err(e)) = resultat {
        erreurs.push(e);
    }
    erreurs
}
