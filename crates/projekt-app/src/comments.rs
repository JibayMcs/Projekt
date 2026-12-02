//! Notes and frames of the editor: display on top of the graph, moving, resizing
//! and editing. Each change is a `Command` applied by the `History`; a moved frame
//! takes along, in the same batch, the nodes it groups.

use egui::{Align2, Color32, FontId, Id, LayerId, Order, Rect, Sense, Stroke, StrokeKind, emath::TSTransform, pos2, vec2};
use projekt_graph::{Command, CommentId, Comment, CommentKind, History, NodeId};

use crate::sync::{self, apply};

/// Comment being edited (changed here, applied in one go by "Appliquer").
pub struct CommentEdit {
    pub id: CommentId,
    pub kind: CommentKind,
    pub title: String,
    pub text: String,
    pub color: [u8; 4],
}

#[derive(Default)]
pub struct CommentsState {
    pub edit: Option<CommentEdit>,
    /// Frame being moved and the nodes it takes along (fixed at the start of the gesture).
    drag: Option<(CommentId, Vec<NodeId>)>,
}

impl CommentsState {
    pub fn edit(&mut self, c: &Comment) {
        self.edit = Some(CommentEdit { id: c.id, kind: c.kind, title: c.title.clone(), text: c.text.clone(), color: c.color });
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

const HEIGHT_TITLE: f32 = 24.0;
const HANDLE: f32 = 16.0;

fn color(c: [u8; 4], alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], ((c[3] as u16 * alpha as u16) / 255) as u8)
}

enum Action {
    StartEdit(CommentId),
    Move(CommentId, [f32; 2]),
    End,
    Resize(CommentId, [f32; 2]),
    Edit(CommentId),
    Delete(CommentId),
}

/// Shows the graph comments in the editor area and applies gestures.
/// Returns the error messages to report.
/// Only those of the displayed component (`level`, `None`: root) are shown.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ctx: &egui::Context,
    area: Rect,
    to_global: TSTransform,
    h: &mut History,
    state: &mut CommentsState,
    gesture: u64,
    level: Option<projekt_graph::NodeId>,
) -> Vec<String> {
    let scale = to_global.scaling;
    let mut actions: Vec<Action> = vec![];
    let comments: Vec<Comment> = h.graph().comments().filter(|c| c.parent == level).cloned().collect();
    for c in &comments {
        let r = to_global * Rect::from_min_size(pos2(c.position[0], c.position[1]), vec2(c.size[0], c.size[1]));
        if !r.intersects(area) {
            continue;
        }
        let font = FontId::proportional((13.0 * scale).clamp(5.0, 48.0));
        let note = c.kind == CommentKind::Note;
        let id = Id::NULL.with(("comment", c.id.0));
        if !note {
            // Frame background (translucent: the nodes stay readable underneath).
            let p = ctx.layer_painter(LayerId::new(Order::Middle, id.with("background"))).with_clip_rect(area);
            p.rect(r, 6.0 * scale, color(c.color, 28), Stroke::new(1.5, color(c.color, 170)), StrokeKind::Inside);
        }
        // Interactive area: title strip of a frame, or the whole note.
        let top = if note { r.height() } else { (HEIGHT_TITLE * scale).min(r.height()) };
        let response = egui::Area::new(id).order(Order::Middle).fixed_pos(r.min).constrain(false).show(ctx, |ui| {
            ui.set_clip_rect(area);
            let (rect, rep) = ui.allocate_exact_size(vec2(r.width(), top), Sense::click_and_drag());
            let p = ui.painter();
            if note {
                p.rect(rect, 4.0 * scale, color(c.color, 215), Stroke::new(1.0, Color32::from_black_alpha(120)), StrokeKind::Inside);
                let margin = 6.0 * scale;
                let text = if c.text.is_empty() { projekt_i18n::t!("comments.note.empty") } else { c.text.clone() };
                let gallery = p.layout(text, font.clone(), Color32::from_gray(25), (rect.width() - 2.0 * margin).max(10.0));
                p.with_clip_rect(rect.shrink(1.0)).galley(rect.min + vec2(margin, margin), gallery, Color32::from_gray(25));
            } else {
                p.rect_filled(rect, 6.0 * scale, color(c.color, 110));
                p.text(rect.left_center() + vec2(8.0 * scale, 0.0), Align2::LEFT_CENTER, &c.title, font.clone(), Color32::WHITE);
            }
            rep
        });
        let rep = response.inner;
        if rep.drag_started() {
            actions.push(Action::StartEdit(c.id));
        }
        if rep.dragged() {
            let d = rep.drag_delta() / scale;
            actions.push(Action::Move(c.id, [d.x, d.y]));
        }
        if rep.drag_stopped() {
            actions.push(Action::End);
        }
        if rep.double_clicked() {
            actions.push(Action::Edit(c.id));
        }
        rep.context_menu(|ui| {
            if ui.button(projekt_i18n::t!("comments.menu.edit")).clicked() {
                actions.push(Action::Edit(c.id));
                ui.close();
            }
            if ui.button(projekt_i18n::t!("comments.menu.delete")).clicked() {
                actions.push(Action::Delete(c.id));
                ui.close();
            }
        });
        // Resize handle, at the bottom right.
        let size = (HANDLE * scale).clamp(8.0, 40.0);
        let handle = egui::Area::new(id.with("handle")).order(Order::Middle).fixed_pos(r.max - vec2(size, size)).constrain(false).show(ctx, |ui| {
            ui.set_clip_rect(area);
            let (rect, rep) = ui.allocate_exact_size(vec2(size, size), Sense::drag());
            let t = rect.shrink(3.0);
            ui.painter().line_segment([t.right_top(), t.left_bottom()], Stroke::new(1.5, color(c.color, 220)));
            ui.painter().line_segment([t.right_center() + vec2(0.0, 2.0), t.center_bottom()], Stroke::new(1.5, color(c.color, 220)));
            rep.on_hover_cursor(egui::CursorIcon::ResizeNwSe)
        });
        if handle.inner.dragged() {
            let d = handle.inner.drag_delta() / scale;
            actions.push(Action::Resize(c.id, [d.x, d.y]));
        }
    }

    let mut errors = vec![];
    for a in actions {
        let r = match a {
            Action::StartEdit(id) => {
                let nodes = h
                    .graph()
                    .comment(id)
                    .filter(|c| c.kind == CommentKind::Frame)
                    .map(|c| sync::nodes_in_frame(h.graph(), c))
                    .unwrap_or_default();
                state.drag = Some((id, nodes));
                Ok(None)
            }
            Action::End => {
                state.drag = None;
                Ok(None)
            }
            Action::Move(id, d) => {
                let nodes = state.drag.as_ref().filter(|(g, _)| *g == id).map(|(_, n)| n.clone()).unwrap_or_default();
                match sync::command_move_frame(h.graph(), id, &nodes, d) {
                    Some(cmd) => apply(h, cmd, Some(&format!("comment:{}:{gesture}", id.0))),
                    None => Ok(None),
                }
            }
            Action::Resize(id, d) => match h.graph().comment(id).cloned() {
                Some(mut c) => {
                    c.size = [(c.size[0] + d[0]).max(80.0), (c.size[1] + d[1]).max(40.0)];
                    apply(h, Command::UpdateComment { comment: c }, Some(&format!("size:{}:{gesture}", id.0)))
                }
                None => Ok(None),
            },
            Action::Edit(id) => {
                if let Some(c) = h.graph().comment(id) {
                    state.edit(c);
                }
                Ok(None)
            }
            Action::Delete(id) => apply(h, Command::RemoveComment { id }, None),
        };
        if let Err(e) = r {
            errors.push(e);
        }
    }
    errors
}

/// Edit window of a note or a frame: everything is applied at once (one undo step).
pub fn window_edit(ctx: &egui::Context, h: &mut History, state: &mut CommentsState) -> Vec<String> {
    let Some(e) = &mut state.edit else { return vec![] };
    let (mut apply_, mut undo, mut delete) = (false, false, false);
    let title = if e.kind == CommentKind::Note { projekt_i18n::t!("comments.edit.note_title") } else { projekt_i18n::t!("comments.edit.frame_title") };
    egui::Window::new(title).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        if e.kind == CommentKind::Frame {
            ui.label(projekt_i18n::t!("comments.edit.frame_name"));
            let r = ui.add(egui::TextEdit::singleline(&mut e.title).margin(crate::theme::FIELD_MARGIN).desired_width(320.0));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                apply_ = true;
            }
        } else {
            ui.label(projekt_i18n::t!("comments.edit.note_text"));
            ui.add(egui::TextEdit::multiline(&mut e.text).desired_width(320.0).desired_rows(5));
        }
        ui.label(projekt_i18n::t!("comments.edit.color"));
        ui.horizontal(|ui| {
            for c in PALETTE {
                let (r, rep) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                ui.painter().rect_filled(r, 3.0, color(c, 255));
                if e.color == c {
                    ui.painter().rect_stroke(r, 3.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
                }
                if rep.clicked() {
                    e.color = c;
                }
            }
            let mut c = Color32::from_rgba_unmultiplied(e.color[0], e.color[1], e.color[2], e.color[3]);
            if ui.color_edit_button_srgba(&mut c).changed() {
                e.color = c.to_srgba_unmultiplied();
            }
        });
        ui.horizontal(|ui| {
            apply_ |= ui.button(projekt_i18n::t!("comments.edit.apply")).clicked();
            undo = ui.button(projekt_i18n::t!("comments.edit.cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
            delete = ui.button(projekt_i18n::t!("comments.edit.delete")).clicked();
        });
    });
    let mut errors = vec![];
    let Some(e) = state.edit.as_ref() else { return errors };
    let id = e.id;
    let result = if delete {
        Some(apply(h, Command::RemoveComment { id }, None))
    } else if apply_ {
        h.graph().comment(id).cloned().map(|mut c| {
            c.title = if e.kind == CommentKind::Frame && e.title.trim().is_empty() { c.title.clone() } else { e.title.clone() };
            c.text = e.text.clone();
            c.color = e.color;
            apply(h, Command::UpdateComment { comment: c }, None)
        })
    } else {
        None
    };
    if delete || apply_ || undo {
        state.edit = None;
    }
    if let Some(Err(e)) = result {
        errors.push(e);
    }
    errors
}
