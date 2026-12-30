//! Notes and frames of the editor: display on top of the graph, moving, resizing
//! and editing. Each change is a `Command` applied by the `History`; a moved frame
//! takes along, in the same batch, the nodes it groups.

use egui::{Color32, FontId, Id, LayerId, Order, Rect, Sense, Stroke, StrokeKind, emath::TSTransform, pos2, vec2};
use projekt_graph::{Command, CommentId, Comment, CommentKind, History, NodeId};

use crate::sync::{self, apply};
use crate::theme;

/// Comment being edited (changed here, applied in one go by "Appliquer").
pub struct CommentEdit {
    pub id: CommentId,
    pub kind: CommentKind,
    pub title: String,
    pub text: String,
    pub color: [u8; 4],
    /// The comment when the window opened: what "Annuler" goes back to.
    opened: Comment,
    /// What the graph last received from the window (`opened` until a first commit).
    committed: Comment,
}

impl CommentEdit {
    /// Title to give to the comment: a frame never loses its name.
    fn valid_title<'a>(&'a self, current: &'a str) -> &'a str {
        if self.kind == CommentKind::Frame && self.title.trim().is_empty() { current } else { &self.title }
    }
}

#[derive(Default)]
pub struct CommentsState {
    pub edit: Option<CommentEdit>,
    /// Frame being moved and the nodes it takes along (fixed at the start of the gesture).
    drag: Option<(CommentId, Vec<NodeId>)>,
}

impl CommentsState {
    pub fn edit(&mut self, c: &Comment) {
        self.edit = Some(CommentEdit {
            id: c.id,
            kind: c.kind,
            title: c.title.clone(),
            text: c.text.clone(),
            color: c.color,
            opened: c.clone(),
            committed: c.clone(),
        });
    }

    /// Commits what was typed in the edit window since the last commit; the window stays open.
    /// Only the fields changed there are written: an untouched window never overwrites a change
    /// made elsewhere (undo, agent) and adds no undo step.
    pub fn commit(&mut self, h: &mut History) -> Result<(), String> {
        let Some(e) = &mut self.edit else { return Ok(()) };
        let Some(mut c) = h.graph().comment(e.id).cloned() else { return Ok(()) };
        let mut committed = e.committed.clone();
        committed.title = e.valid_title(&e.committed.title).to_owned();
        committed.text = e.text.clone();
        committed.color = e.color;
        if committed.title != e.committed.title {
            c.title = committed.title.clone();
        }
        if committed.text != e.committed.text {
            c.text = committed.text.clone();
        }
        if committed.color != e.committed.color {
            c.color = committed.color;
        }
        update(h, c)?;
        e.committed = committed;
        Ok(())
    }

    /// Cross or Escape of the edit window: keeps what was typed (undo takes it back), "Annuler" is
    /// the way to drop it. The window stays open if the text could not be written.
    fn close(&mut self, h: &mut History) -> Result<(), String> {
        self.commit(h)?;
        self.edit = None;
        Ok(())
    }

    /// "Annuler" of the edit window: takes back what a save or a refused closing committed
    /// meanwhile (one undo step), unless it was changed elsewhere since.
    fn cancel(&mut self, h: &mut History) -> Result<(), String> {
        let Some(e) = self.edit.take() else { return Ok(()) };
        let Some(mut c) = h.graph().comment(e.id).cloned() else { return Ok(()) };
        if c.title == e.committed.title {
            c.title = e.opened.title;
        }
        if c.text == e.committed.text {
            c.text = e.opened.text;
        }
        if c.color == e.committed.color {
            c.color = e.opened.color;
        }
        update(h, c)
    }
}

/// Writes `comment` as one undo step, or nothing if the graph already holds it.
fn update(h: &mut History, comment: Comment) -> Result<(), String> {
    if h.graph().comment(comment.id) == Some(&comment) {
        return Ok(());
    }
    apply(h, Command::UpdateComment { comment }, None).map(|_| ())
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
    let pointer = ctx.pointer_hover_pos();
    for c in &comments {
        let note = c.kind == CommentKind::Note;
        let mut r = to_global * Rect::from_min_size(pos2(c.position[0], c.position[1]), vec2(c.size[0], c.size[1]));
        let padding = theme::COMMENT_PADDING * scale;
        let radius = theme::RADIUS as f32 * scale;
        // A note hugs its text: its width is the user's, its height that of the wrapped text.
        let gallery = note.then(|| {
            let text = if c.text.is_empty() { projekt_i18n::t!("comments.note.empty") } else { c.text.clone() };
            let fill = color(c.color, 255);
            let font = FontId::proportional(theme::NOTE_TEXT * scale);
            ctx.fonts_mut(|f| f.layout(text, font, theme::text_on(fill), (r.width() - 2.0 * padding).max(1.0)))
        });
        if let Some(g) = &gallery {
            r.set_height(g.size().y + 2.0 * padding);
        }
        if !r.intersects(area) {
            continue;
        }
        let id = Id::NULL.with(("comment", c.id.0));
        let title_font = FontId::proportional(theme::FRAME_TITLE * scale);
        let band = ctx.fonts_mut(|f| f.row_height(&title_font)) + 2.0 * padding;
        if !note {
            // Frame: one translucent surface and one outline, BEHIND the nodes. The editor paints
            // its background on the background layer and its nodes on a sublayer drawn right
            // above it: painted on the background layer, the frame sits between the two, so it
            // never tints the nodes nor their previews.
            let p = ctx.layer_painter(LayerId::background()).with_clip_rect(area);
            p.rect(r, radius, color(c.color, 28), Stroke::new(theme::STROKE_ACCENT, color(c.color, 170)), StrokeKind::Inside);
        }
        // Interactive area: title band of a frame, or the whole note.
        let top = if note { r.height() } else { band.min(r.height()) };
        let response = egui::Area::new(id).order(Order::Middle).fixed_pos(r.min).constrain(false).show(ctx, |ui| {
            ui.set_clip_rect(area);
            let (rect, rep) = ui.allocate_exact_size(vec2(r.width(), top), Sense::click_and_drag());
            let p = ui.painter();
            if let Some(g) = gallery {
                // Note: an opaque sticky, one fill and one outline.
                p.rect(rect, radius, color(c.color, 255), Stroke::new(theme::STROKE, Color32::from_black_alpha(90)), StrokeKind::Inside);
                p.with_clip_rect(rect.intersect(area)).galley(rect.min + vec2(padding, padding), g, theme::TEXT_HEADER);
            } else {
                // Title band: the top of the frame, its lower corners square (it continues the frame).
                let corners = egui::CornerRadius { nw: radius as u8, ne: radius as u8, sw: 0, se: 0 };
                p.rect_filled(rect, corners, color(c.color, 110));
                let title = p.layout_no_wrap(c.title.clone(), title_font.clone(), theme::text_on(color(c.color, 255)));
                let room = (rect.width() - 2.0 * padding).max(0.0);
                let clip = Rect::from_min_size(rect.min + vec2(padding, 0.0), vec2(room, rect.height())).intersect(area);
                let at = pos2(rect.left() + padding, rect.center().y - title.size().y / 2.0);
                let whole = title.size().x <= room;
                if whole {
                    p.with_clip_rect(clip).galley(at, title, Color32::WHITE);
                } else {
                    // Title longer than the frame: shortened with an ellipsis, whole in a tooltip.
                    let mut job = egui::text::LayoutJob::simple_singleline(c.title.clone(), title_font.clone(), theme::text_on(color(c.color, 255)));
                    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
                    let short = p.layout_job(job);
                    p.with_clip_rect(clip).galley(at, short, Color32::WHITE);
                }
                if !whole {
                    return rep.on_hover_text(c.title.clone());
                }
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
        // Resize handle, at the bottom right: the grip is drawn only while the comment is hovered.
        let size = theme::NODE_GRIP * 2.0 * scale;
        let hovered = pointer.is_some_and(|p| r.contains(p) && area.contains(p));
        let handle = egui::Area::new(id.with("handle")).order(Order::Middle).fixed_pos(r.max - vec2(size, size)).constrain(false).show(ctx, |ui| {
            ui.set_clip_rect(area);
            let (rect, rep) = ui.allocate_exact_size(vec2(size, size), Sense::drag());
            if hovered || rep.dragged() {
                let t = rect.shrink(size * 0.25);
                let stroke = Stroke::new(theme::STROKE_ACCENT, if note { theme::text_on(color(c.color, 255)) } else { color(c.color, 220) });
                ui.painter().line_segment([t.right_top(), t.left_bottom()], stroke);
                ui.painter().line_segment([t.right_center(), t.center_bottom()], stroke);
            }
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
                    // A note's height follows its text: only its width is resized.
                    let dy = if c.kind == CommentKind::Note { 0.0 } else { d[1] };
                    c.size = [(c.size[0] + d[0]).max(80.0), (c.size[1] + dy).max(40.0)];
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
    let shown = theme::Floating::dialog(("comment-edit", e.id.0), title).show(ctx, |ui| {
        if e.kind == CommentKind::Frame {
            ui.label(projekt_i18n::t!("comments.edit.frame_name"));
            let r = ui.add(egui::TextEdit::singleline(&mut e.title).margin(theme::FIELD_MARGIN).desired_width(ui.available_width()));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                apply_ = true;
            }
        } else {
            ui.label(projekt_i18n::t!("comments.edit.note_text"));
            ui.add(egui::TextEdit::multiline(&mut e.text).margin(theme::FIELD_MARGIN).desired_width(ui.available_width()).desired_rows(theme::COMMENT_TEXT_ROWS));
        }
        ui.add_space(theme::SPACE_S);
        ui.label(projekt_i18n::t!("comments.edit.color"));
        ui.horizontal(|ui| {
            for c in PALETTE {
                let (r, rep) = ui.allocate_exact_size(vec2(theme::COMMENT_SWATCH, theme::COMMENT_SWATCH), Sense::click());
                ui.painter().rect_filled(r, theme::RADIUS_SMALL, color(c, 255));
                if e.color == c {
                    ui.painter().rect_stroke(r, theme::RADIUS_SMALL, theme::stroke(theme::STROKE_STRONG, theme::TEXT_HEADER), StrokeKind::Outside);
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
        // Validation rightmost, then cancel, the destructive action leftmost.
        theme::window_actions(ui, |ui| {
            apply_ |= theme::button_primary(ui, true, &projekt_i18n::t!("comments.edit.apply")).clicked();
            undo = ui.button(projekt_i18n::t!("comments.edit.cancel")).clicked();
            delete = ui.button(projekt_i18n::t!("comments.edit.delete")).clicked();
        });
    });
    let id = e.id;
    let result = if delete {
        state.edit = None;
        apply(h, Command::RemoveComment { id }, None).map(|_| ())
    } else if apply_ {
        let edited = h.graph().comment(id).cloned().map(|mut c| {
            c.title = e.valid_title(&c.title).to_owned();
            c.text = e.text.clone();
            c.color = e.color;
            c
        });
        state.edit = None;
        edited.map_or(Ok(()), |c| update(h, c))
    } else if undo {
        state.cancel(h)
    } else {
        if shown.closed { state.close(h) } else { Ok(()) }
    };
    result.err().into_iter().collect()
}

#[cfg(test)]
mod tests {
    use projekt_graph::Graph;

    use super::*;

    fn note() -> (History, CommentsState, CommentId) {
        let mut h = History::new(Graph::new());
        let mut c = Comment::new(CommentKind::Note, [0.0, 0.0], [220.0, 120.0]);
        c.text = "before".into();
        h.apply(Command::AddComment { comment: c }).unwrap();
        let c = h.graph().comments().next().unwrap().clone();
        let mut state = CommentsState::default();
        state.edit(&c);
        (h, state, c.id)
    }

    fn text(h: &History, id: CommentId) -> &str {
        &h.graph().comment(id).unwrap().text
    }

    #[test]
    fn commit_writes_the_text_once_and_cancel_takes_it_back() {
        let (mut h, mut state, id) = note();
        let start = h.graph().revision();
        state.commit(&mut h).unwrap();
        assert_eq!(h.graph().revision(), start, "nothing typed, no step");
        state.edit.as_mut().unwrap().text = "typed".into();
        state.commit(&mut h).unwrap();
        assert_eq!(text(&h, id), "typed");
        let once = h.graph().revision();
        state.commit(&mut h).unwrap();
        assert_eq!(h.graph().revision(), once, "same text, no second step");
        assert!(state.edit.is_some(), "the window stays open");
        state.cancel(&mut h).unwrap();
        assert_eq!(text(&h, id), "before");
        assert!(state.edit.is_none());
        h.undo().unwrap();
        assert_eq!(text(&h, id), "typed", "taking it back is one undo step");
    }

    #[test]
    fn closing_keeps_what_was_typed_in_one_undo_step() {
        let (mut h, mut state, id) = note();
        state.edit.as_mut().unwrap().text = "typed".into();
        state.close(&mut h).unwrap();
        assert!(state.edit.is_none());
        assert_eq!(text(&h, id), "typed");
        h.undo().unwrap();
        assert_eq!(text(&h, id), "before");
    }

    #[test]
    fn an_untouched_window_keeps_a_change_made_elsewhere() {
        let (mut h, mut state, id) = note();
        let mut c = h.graph().comment(id).unwrap().clone();
        c.text = "elsewhere".into();
        h.apply(Command::UpdateComment { comment: c }).unwrap();
        state.commit(&mut h).unwrap();
        assert_eq!(text(&h, id), "elsewhere");
        state.cancel(&mut h).unwrap();
        assert_eq!(text(&h, id), "elsewhere");
    }
}
