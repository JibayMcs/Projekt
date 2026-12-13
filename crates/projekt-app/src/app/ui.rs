//! Live UI: toolbar (time, previews, output, transport, load), left panel (library and tree),
//! drag and drop, wire menu and empty state.

use egui::{Align, Layout, Sense, Shape, Stroke, StrokeKind};

use super::*;
use crate::help::{self, ChoiceEmpty};
use crate::catalog::{Request as RequestCatalog, DragNode};
use crate::drop::{self, Drop};
use crate::layout::Left;
use crate::toasts::Level;

/// Transport source shown in the toolbar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SourceTransport {
    Ableton,
    Audio,
}

/// Context menu of a wire (right click), opened at screen point `pos`.
pub(super) struct FilMenu {
    pub of: (NodeId, String),
    pub to: (NodeId, String),
    pub pos: Pos2,
}

#[derive(Clone, Copy)]
enum Icon {
    Playback,
    Pause,
    Fullscreen,
    Windows,
    Start,
}

/// Square button with a drawn icon (no dependency on a symbol font).
fn button_icon(
    ui: &mut egui::Ui,
    icon: Icon,
    active: bool,
    color_active: Color32,
    help: &str,
) -> egui::Response {
    let (rect, rep) = ui.allocate_exact_size(vec2(30.0, 26.0), Sense::click());
    let rep = rep.on_hover_text(help);
    let activatable = ui.is_enabled();
    let background = if active {
        color_active.gamma_multiply(0.28)
    } else if rep.hovered() && activatable {
        Color32::from_rgb(58, 63, 76)
    } else {
        Color32::from_rgb(42, 45, 53)
    };
    let p = ui.painter();
    p.rect_filled(rect, 5.0, background);
    p.rect_stroke(
        rect,
        5.0,
        Stroke::new(
            1.0,
            if active {
                color_active.gamma_multiply(0.8)
            } else if rep.hovered() && activatable {
                theme::ACCENT
            } else {
                Color32::from_rgb(58, 62, 72)
            },
        ),
        StrokeKind::Inside,
    );
    let c = rect.center();
    let col = if !activatable {
        theme::TEXT_SOFT.gamma_multiply(0.45)
    } else if active {
        color_active
    } else {
        theme::TEXT
    };
    match icon {
        Icon::Playback => {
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
        Icon::Pause => {
            for dx in [-5.0, 1.5] {
                p.rect_filled(
                    egui::Rect::from_min_size(c + vec2(dx, -6.0), vec2(3.5, 12.0)),
                    1.0,
                    col,
                );
            }
        }
        Icon::Start => {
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
        Icon::Fullscreen => {
            let s = Stroke::new(1.8, col);
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner = c + vec2(sx * 6.5, sy * 5.5);
                p.line_segment([corner, corner + vec2(-sx * 4.0, 0.0)], s);
                p.line_segment([corner, corner + vec2(0.0, -sy * 4.0)], s);
            }
        }
        Icon::Windows => {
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

/// `m:ss` time of a position in seconds.
fn mmss(s: f32) -> String {
    let s = if s.is_finite() { s.max(0.0) } else { 0.0 } as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Thin vertical separator between two toolbar groups.
fn separator(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 22.0), Sense::hover());
    ui.painter().line_segment(
        [
            rect.center_top() + vec2(0.0, 2.0),
            rect.center_bottom() - vec2(0.0, 2.0),
        ],
        Stroke::new(1.0, theme::BORDER),
    );
}

impl App {
    /// Notification (toast) of a given level.
    pub(super) fn notify(&mut self, level: Level, text: impl Into<String>) {
        self.toasts.push(level, text, Instant::now());
    }

    /// First audio player of the project, the selected one taking priority.
    pub(super) fn main_player(&self) -> Option<NodeId> {
        let g = self.project.history.graph();
        let is = |n: NodeId| g.node(n).is_some_and(|x| x.kind == "audio.player");
        self.selection
            .iter()
            .copied()
            .find(|n| is(*n))
            .or_else(|| g.nodes().find(|n| n.kind == "audio.player").map(|n| n.id))
    }

    pub(super) fn source_effective(&self) -> SourceTransport {
        self.source_transport
            .unwrap_or(if self.main_player().is_some() {
                SourceTransport::Audio
            } else {
                SourceTransport::Ableton
            })
    }

    fn channel_player(&self, n: NodeId, name: &str) -> f32 {
        self.engine
            .channels(n)
            .iter()
            .find(|(c, _)| c == name)
            .map_or(0.0, |(_, v)| *v)
    }

    /// Toolbar under the menu: time, previews, output, transport, frame rate and load.
    pub(super) fn bar_tools(&mut self, ui: &mut egui::Ui) -> Vec<Act> {
        let mut actions = vec![];
        let mut mode = None;
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            // Project time.
            let paused = self.settings.clock.paused();
            let help = if paused { projekt_i18n::t!("toolbar.time.play.tooltip") } else { projekt_i18n::t!("toolbar.time.pause.tooltip") };
            if button_icon(ui, if paused { Icon::Playback } else { Icon::Pause }, paused, theme::WARNING, &help).clicked() {
                actions.push(Act::TogglePause);
            }
            let t = self.settings.clock.time(Instant::now());
            ui.label(RichText::new(format!("{}:{:04.1}", (t as u32) / 60, t % 60.0)).monospace().color(if paused { theme::WARNING } else { theme::TEXT }))
                .on_hover_text(projekt_i18n::t!("toolbar.time.label.tooltip"));
            separator(ui);

            // Preview mode.
            ui.label(RichText::new(projekt_i18n::t!("toolbar.previews.label")).color(theme::TEXT_SOFT)).on_hover_text(projekt_i18n::t!("toolbar.previews.tooltip"));
            egui::Frame::new().fill(theme::BACKGROUND_HOLLOW).corner_radius(egui::CornerRadius::same(6)).inner_margin(egui::Margin::same(2)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for m in PreviewMode::ALL {
                    if ui.selectable_label(self.settings.mode == m, m.label()).on_hover_text(m.description()).clicked() {
                        mode = Some(m);
                    }
                }
            });
            separator(ui);

            // Render frame rate limit (engine and outputs).
            ui.label(RichText::new(projekt_i18n::t!("toolbar.frame_rate.label")).color(theme::TEXT_SOFT)).on_hover_text(
                projekt_i18n::t!("toolbar.frame_rate.tooltip"),
            );
            egui::ComboBox::from_id_salt("frame_rate_limit").selected_text(self.limit_frame_rate.label()).width(104.0).show_ui(ui, |ui| {
                for l in crate::frame_rate::FrameLimit::ALL {
                    ui.selectable_value(&mut self.limit_frame_rate, l, l.label());
                }
            });
            separator(ui);

            // Output.
            let a_output = !self.nodes_output().is_empty();
            ui.add_enabled_ui(a_output, |ui| {
                let help_full = if a_output { projekt_i18n::t!("toolbar.fullscreen.label") } else { projekt_i18n::t!("toolbar.output.no_screen_node") };
                let full = self.outputs.values().any(|f| f.fullscreen);
                if button_icon(ui, Icon::Fullscreen, full, theme::ACCENT, &help_full).clicked() {
                    actions.push(Act::Fullscreen);
                }
                let help_windows = if a_output { projekt_i18n::t!("toolbar.output.open_windows") } else { projekt_i18n::t!("toolbar.output.no_screen_node") };
                let open = self.outputs.values().any(|f| f.open);
                if button_icon(ui, Icon::Windows, open, theme::ACCENT, &help_windows).clicked() {
                    actions.push(Act::OpenOutputs);
                }
            });
            separator(ui);

            // Transport source.
            let source = self.source_effective();
            ui.label(RichText::new(projekt_i18n::t!("toolbar.transport.label")).color(theme::TEXT_SOFT)).on_hover_text(projekt_i18n::t!("toolbar.transport.source.tooltip"));
            egui::Frame::new().fill(theme::BACKGROUND_HOLLOW).corner_radius(egui::CornerRadius::same(6)).inner_margin(egui::Margin::same(2)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (s, t, help) in [
                    (SourceTransport::Ableton, "Ableton".to_string(), projekt_i18n::t!("toolbar.transport.ableton.tooltip")),
                    (SourceTransport::Audio, projekt_i18n::t!("toolbar.transport.audio_player.label"), projekt_i18n::t!("toolbar.transport.audio_player.tooltip")),
                ] {
                    if ui.selectable_label(source == s, t).on_hover_text(help).clicked() {
                        self.source_transport = Some(s);
                    }
                }
            });
            match source {
                SourceTransport::Ableton => self.indicator_ableton(ui),
                SourceTransport::Audio => self.transport_audio(ui, &mut actions),
            }

            separator(ui);
            // Performance view (F10): plays the set in place of the graph editor.
            let tip = format!("{} (F10)", projekt_i18n::t!("perfview.toggle.tooltip"));
            let button = egui::Button::new(RichText::new(egui_phosphor::regular::MONITOR_PLAY).size(16.0)).selected(self.performance.active);
            if ui.add(button).on_hover_text(tip).clicked() {
                self.performance.toggle(&mut self.panels);
            }
            // Frame rate and load, on the right.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.indicator_load(ui));
        });
        ui.add_space(3.0);
        if let Some(m) = mode {
            self.set_mode(m);
        }
        actions
    }

    /// Play, pause, position and time of the project's audio player.
    fn transport_audio(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Act>) {
        let Some(n) = self.main_player() else {
            ui.label(RichText::new(projekt_i18n::t!("toolbar.audio.none.label")).color(theme::TEXT_SOFT))
                .on_hover_text(projekt_i18n::t!("toolbar.audio.none.tooltip"));
            return;
        };
        let plays = self.channel_player(n, "playing") > 0.5;
        let (pos, duration) = (
            self.channel_player(n, "position"),
            self.channel_player(n, "duration"),
        );
        let name = self
            .project
            .history
            .graph()
            .node(n)
            .map(|x| x.name.clone())
            .unwrap_or_default();
        if button_icon(
            ui,
            Icon::Start,
            false,
            theme::ACCENT,
            &projekt_i18n::t!("toolbar.audio.restart.tooltip"),
        )
        .clicked()
        {
            actions.push(Act::PlayerGo(n, 0.0));
        }
        let help = if plays {
            projekt_i18n::t!("toolbar.audio.pause.tooltip")
        } else {
            projekt_i18n::t!("toolbar.audio.play.tooltip")
        };
        if button_icon(
            ui,
            if plays { Icon::Pause } else { Icon::Playback },
            plays,
            theme::OK,
            &help,
        )
        .clicked()
        {
            actions.push(if plays {
                Act::PlayerPause(n)
            } else {
                Act::PlayerPlayback(n)
            });
        }
        let mut value = self
            .seek
            .map_or(pos, |(_, v)| v)
            .clamp(0.0, duration.max(0.001));
        ui.spacing_mut().slider_width = 150.0;
        let rep = ui.add_enabled(
            duration > 0.0,
            egui::Slider::new(&mut value, 0.0..=duration.max(0.001)).show_value(false),
        );
        let rep = rep.on_hover_text(projekt_i18n::t!("toolbar.audio.position.tooltip", name = name));
        if rep.dragged() {
            self.seek = Some((n, value));
        } else if rep.drag_stopped() || rep.changed() {
            actions.push(Act::PlayerGo(n, value));
            self.seek = None;
        }
        ui.label(RichText::new(format!("{} / {}", mmss(value), mmss(duration))).monospace())
            .on_hover_text(projekt_i18n::t!("toolbar.audio.position_duration.tooltip"));
    }

    /// Frame rate (fps) and evaluation load (bar: share of the per-frame budget at 60 fps).
    fn indicator_load(&mut self, ui: &mut egui::Ui) {
        let color = if self.fps >= 50.0 {
            theme::OK
        } else if self.fps >= 25.0 {
            theme::WARNING
        } else {
            theme::ERROR_TEXT
        };
        let part = (self.time_rendered_ms / (1000.0 / 60.0)).clamp(0.0, 1.0);
        let color_load = if part < 0.6 {
            theme::OK
        } else if part < 0.9 {
            theme::WARNING
        } else {
            theme::ERROR_TEXT
        };
        let help = projekt_i18n::t!("toolbar.performance.tooltip", fps = format!("{:.0}", self.fps), ms = format!("{:.2}", self.time_rendered_ms));
        let (area, rep) = ui.allocate_exact_size(vec2(58.0, 12.0), Sense::hover());
        rep.on_hover_text(help.clone());
        ui.painter().rect_filled(area, 3.0, theme::BACKGROUND_HOLLOW);
        ui.painter().rect_filled(
            egui::Rect::from_min_size(
                area.min,
                vec2((area.width() * part).max(2.0), area.height()),
            ),
            3.0,
            color_load,
        );
        ui.label(
            RichText::new(format!("{:4.0} i/s", self.fps))
                .monospace()
                .color(color),
        )
        .on_hover_text(help);
        let (badge, _) = ui.allocate_exact_size(vec2(9.0, 9.0), Sense::hover());
        ui.painter().circle_filled(badge.center(), 4.0, color);
    }

    /// Left panel: Library and Tree tabs.
    pub(super) fn panel_left(&mut self, ui: &mut egui::Ui) -> Vec<Act> {
        let mut actions = vec![];
        ui.horizontal(|ui| {
            for (g, t, help) in [
                (
                    Left::Library,
                    projekt_i18n::t!("panel.library.title"),
                    projekt_i18n::t!("panel.library.tooltip"),
                ),
                (
                    Left::Tree,
                    projekt_i18n::t!("panel.tree.title"),
                    projekt_i18n::t!("panel.tree.tooltip"),
                ),
            ] {
                if ui
                    .selectable_label(self.mep.tab_left == g, t)
                    .on_hover_text(help)
                    .clicked()
                {
                    self.mep.tab_left = g;
                }
            }
        });
        ui.separator();
        match self.mep.tab_left {
            Left::Library => {
                if let Some(RequestCatalog::Add(kind)) =
                    self.catalog.show(ui, self.level().is_some())
                {
                    actions.push(Act::AddNode(kind));
                }
            }
            Left::Tree => self.tree(ui),
        }
        actions
    }

    /// Opens the library and focuses its search field (Ctrl+B).
    pub(super) fn open_library(&mut self) {
        self.mep.left_open = true;
        self.mep.tab_left = Left::Library;
        self.catalog.focus_search = true;
    }

    /// Persists the layout once it changed and no separator is being dragged anymore.
    pub(super) fn remember_layout(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.pointer.any_down()) || self.mep.equivalent(&self.mep_saved) {
            return;
        }
        match self.config.remember_layout(&self.mep) {
            Ok(()) => self.mep_saved = self.mep,
            Err(e) => {
                self.mep_saved = self.mep;
                self.notify(Level::Error, e);
            }
        }
    }

    /// Graph point under the pointer (or else the last one known in the editor, or the center).
    pub(super) fn point_drop(&self, ctx: &egui::Context) -> [f32; 2] {
        let screen = ctx
            .input(|i| i.pointer.latest_pos())
            .filter(|p| self.rect_editor.contains(*p))
            .or(self.last_cursor)
            .unwrap_or(self.rect_editor.center());
        let p = self.transform.inverse() * screen;
        if p.x.is_finite() && p.y.is_finite() {
            [p.x, p.y]
        } else {
            [0.0, 0.0]
        }
    }

    /// Creates a node of the given kind (`file` parameter set if needed) and selects it.
    pub(super) fn create_node(
        &mut self,
        kind: &str,
        position: [f32; 2],
        file: Option<&Path>,
    ) -> Option<NodeId> {
        let level = self.level();
        let mut cmd = match g_add(self.project.history.graph(), kind, position, level) {
            Ok(c) => c,
            Err(e) => {
                self.notify(Level::Error, e);
                return None;
            }
        };
        if let (Some(f), Command::AddNode { name, .. }) = (file, &mut cmd)
            && let Some(stem) = f.file_stem()
        {
            *name = Some(stem.to_string_lossy().into_owned());
        }
        let id = match apply(&mut self.project.history, cmd, None) {
            Ok(Some(id)) => id,
            Ok(None) => return None,
            Err(e) => {
                self.notify(Level::Error, e);
                return None;
            }
        };
        if let Some(f) = file {
            let value = drop::path_for_project(
                f,
                self.project.path.as_deref().and_then(Path::parent),
            );
            let cmd = Command::SetParam {
                node: id,
                param: "file".into(),
                value: ParamValue::Text(value),
            };
            if let Err(e) = apply(&mut self.project.history, cmd, None) {
                self.notify(Level::Error, e);
            }
        }
        self.selection_manual = vec![id];
        self.selection = vec![id];
        Some(id)
    }

    /// Graph point at the center of the editor (add by double-click in the library).
    pub(super) fn editor_center(&self) -> [f32; 2] {
        let c = self.transform.inverse() * self.rect_editor.center();
        if c.x.is_finite() && c.y.is_finite() {
            [c.x - 84.0, c.y - 40.0]
        } else {
            [0.0, 0.0]
        }
    }

    /// Fills the path parameters of the node under the screen point `p` with the dropped files
    /// it accepts, as one history entry. Returns the files left over.
    fn drop_on_node(&mut self, paths: Vec<PathBuf>, p: egui::Pos2) -> Vec<PathBuf> {
        let Some(node) = self.lasso.node_at(p) else { return paths };
        let folder = self.project.path.as_deref().and_then(Path::parent);
        let g = self.project.history.graph();
        let mut taken: Vec<(NodeId, String)> = Vec::new();
        let mut commands = Vec::new();
        let mut rest = Vec::new();
        for path in paths {
            let Some((owner, param)) = drop::target_param(g, node, &path, path.is_dir(), &taken) else {
                rest.push(path);
                continue;
            };
            // The file of an audio analysis is only read from the File source.
            if param == "file" && g.node(owner).is_some_and(|n| n.kind == "audio.analysis") {
                let source = ParamValue::Int(crate::audio_diagnostics::SOURCE_FILE);
                commands.push(Command::SetParam { node: owner, param: "source".into(), value: source });
            }
            let value = ParamValue::Text(drop::path_for_project(&path, folder));
            commands.push(Command::SetParam { node: owner, param: param.clone(), value });
            taken.push((owner, param));
        }
        if !commands.is_empty() {
            match apply(&mut self.project.history, Command::Batch(commands), None) {
                Ok(_) => {
                    self.selection_manual = vec![node];
                    self.selection = vec![node];
                    self.notify(Level::Success, projekt_i18n::t!("toast.drop.param_set"));
                }
                Err(e) => self.notify(Level::Error, e),
            }
        }
        rest
    }

    /// Dropped files: on a node that accepts them they fill its parameter, otherwise the file
    /// type gives the node, created at the drop point. `on` is the pointer on screen, if known.
    pub(super) fn drop_files(&mut self, paths: Vec<PathBuf>, origin: [f32; 2], on: Option<egui::Pos2>) {
        let paths = match on {
            Some(p) => self.drop_on_node(paths, p),
            None => paths,
        };
        let positions = drop::positions(origin, paths.len());
        let mut created = Vec::new();
        let mut ignored = 0;
        let mut project_to_open = None;
        for (c, pos) in paths.iter().zip(positions) {
            match drop::classify(c) {
                Some(Drop::Node(kind)) => created.extend(self.create_node(kind, pos, Some(c))),
                Some(Drop::Component) => self.import_path(c),
                Some(Drop::Project) => project_to_open = project_to_open.or(Some(c.clone())),
                None => ignored += 1,
            }
        }
        if !created.is_empty() {
            self.selection_manual = created.clone();
            self.selection = created.clone();
            self.notify(
                Level::Success,
                if created.len() == 1 {
                    projekt_i18n::t!("toast.drop.one_node")
                } else {
                    projekt_i18n::t!("toast.drop.many_nodes", count = created.len())
                },
            );
        }
        if ignored > 0 {
            self.notify(Level::Warning, projekt_i18n::t!("toast.drop.unsupported", ignored = ignored));
        }
        if let Some(p) = project_to_open {
            self.request_replacement(Replacement::Open(p));
        }
    }

    /// Drag and drop: node dragged from the library, files coming from the file manager.
    pub(super) fn handle_drops(&mut self, ctx: &egui::Context) {
        // The performance view locks the graph: nothing dropped creates a node or opens a project.
        if self.performance.active {
            let files = ctx.input(|i| !i.raw.dropped_files.is_empty());
            let node = egui::DragAndDrop::has_payload_of_type::<DragNode>(ctx) && ctx.input(|i| i.pointer.any_released());
            if node {
                egui::DragAndDrop::take_payload::<DragNode>(ctx);
            }
            self.pending_drop = None;
            if files || node {
                self.notify(Level::Warning, projekt_i18n::t!("perfview.locked.message"));
            }
            return;
        }
        if let Some(p) = ctx
            .input(|i| i.pointer.latest_pos())
            .filter(|p| self.rect_editor.contains(*p))
        {
            self.last_cursor = Some(p);
        }
        // Node dragged from the library.
        if egui::DragAndDrop::has_payload_of_type::<DragNode>(ctx) {
            let pos = ctx.input(|i| i.pointer.latest_pos());
            let on =
                pos.filter(|p| self.rect_editor.contains(*p) && self.tab == Tab::Editor);
            if on.is_some() {
                ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::unique("drop-zone"),
                ))
                .rect_stroke(
                    self.rect_editor.shrink(3.0),
                    6.0,
                    Stroke::new(2.0, theme::ACCENT.gamma_multiply(0.8)),
                    StrokeKind::Inside,
                );
            }
            if ctx.input(|i| i.pointer.any_released()) {
                let load = egui::DragAndDrop::take_payload::<DragNode>(ctx);
                if let (Some(load), Some(p)) = (load, on) {
                    let g = self.transform.inverse() * p;
                    self.create_node(&load.0, [g.x - 84.0, g.y - 12.0], None);
                }
            }
        }
        // Hovered files: overlay announcing what will be created.
        let hovered: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .hovered_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !hovered.is_empty() {
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("drop-overlay"),
            ));
            let area = self.rect_editor;
            painter.rect_filled(area, 0.0, Color32::from_black_alpha(120));
            painter.rect_stroke(
                area.shrink(6.0),
                8.0,
                Stroke::new(2.0, theme::ACCENT),
                StrokeKind::Inside,
            );
            painter.text(
                area.center() - vec2(0.0, 14.0),
                egui::Align2::CENTER_CENTER,
                projekt_i18n::t!("editor.drop.hint"),
                egui::FontId::proportional(22.0),
                theme::TEXT_HEADER,
            );
            painter.text(
                area.center() + vec2(0.0, 18.0),
                egui::Align2::CENTER_CENTER,
                drop::summary(&hovered),
                egui::FontId::proportional(14.0),
                theme::TEXT_SOFT,
            );
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            self.pending_drop = Some((dropped, Instant::now()));
        }
        // The system gives no pointer position during a file drag: when it is unknown at the drop,
        // the first one received just after is awaited, to know which node was aimed at.
        let pointer = ctx.input(|i| i.pointer.latest_pos());
        if let Some((_, since)) = &self.pending_drop {
            if pointer.is_none() && since.elapsed() < DROP_POINTER_WAIT {
                ctx.request_repaint();
            } else if let Some((paths, _)) = self.pending_drop.take() {
                let origin = self.point_drop(ctx);
                // Only a node actually visible under the pointer: not covered by a window.
                let on = pointer.filter(|p| {
                    self.tab == Tab::Editor
                        && self.rect_editor.contains(*p)
                        && ctx.layer_id_at(*p).is_none_or(|l| l.order == egui::Order::Background)
                });
                self.drop_files(paths, origin, on);
            }
        }
    }

    /// Runs the requests coming from the editor context menus.
    pub(super) fn process_requests(
        &mut self,
        ctx: &egui::Context,
        requests: Vec<crate::view::Request>,
    ) -> Vec<Act> {
        use crate::view::Request as D;
        let mut actions = vec![];
        for d in requests {
            match d {
                D::Select(n) => {
                    if !self.selection.contains(&n) {
                        self.selection_manual = vec![n];
                        self.selection = vec![n];
                    }
                }
                D::Copy => actions.push(Act::Copy),
                D::Cut => actions.push(Act::Cut),
                D::Duplicate => actions.push(Act::Duplicate),
                D::Group => actions.push(Act::Group),
                D::Pin(n) => {
                    if !self.pinned.remove(&n) {
                        self.pinned.insert(n);
                    }
                }
                D::Frame(n) => {
                    self.selection_manual = vec![n];
                    self.selection = vec![n];
                    actions.push(Act::Frame);
                }
                D::ToggleOutput(n) => actions.push(Act::ToggleOutput(n)),
                D::FullscreenOutput(n) => actions.push(Act::FullscreenOutput(n)),
                D::Projectors(n) => actions.push(Act::Projectors(n)),
                D::PlayerPlayback(n) => {
                    let plays = self.channel_player(n, "playing") > 0.5;
                    actions.push(if plays {
                        Act::PlayerPause(n)
                    } else {
                        Act::PlayerPlayback(n)
                    });
                }
                D::PlayerStart(n) => actions.push(Act::PlayerGo(n, 0.0)),
                D::OpenCode(n) => self.code_windows.open(ctx, &self.project.history, n),
                D::Fil { of, to, pos } => self.menu_fil = Some(FilMenu { of, to, pos }),
            }
        }
        actions
    }

    /// Wire context menu: unlink, go to its ends.
    pub(super) fn menu_fil(&mut self, ctx: &egui::Context) {
        let Some(f) = self.menu_fil.as_ref() else {
            return;
        };
        let (of, to, pos) = (f.of.clone(), f.to.clone(), f.pos);
        let g = self.project.history.graph();
        let name = |n: NodeId| {
            g.node(n)
                .map(|x| x.name.clone())
                .unwrap_or_else(|| "?".into())
        };
        let title = projekt_i18n::t!("link.menu.endpoints", from = name(of.0), to = name(to.0));
        let detail = projekt_i18n::t!("link.menu.endpoints", from = of.1, to = to.1);
        let mut close = false;
        let mut unlink = false;
        let mut go = None;
        let area = egui::Area::new(egui::Id::unique("wire-menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(200.0);
                    ui.label(RichText::new(theme::truncate(&title, 34)).strong());
                    ui.label(RichText::new(detail).small().color(theme::TEXT_SOFT));
                    ui.separator();
                    ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                        if ui
                            .button(projekt_i18n::t!("link.menu.unlink.label"))
                            .on_hover_text(projekt_i18n::t!("link.menu.unlink.tooltip"))
                            .clicked()
                        {
                            unlink = true;
                        }
                        if ui
                            .button(projekt_i18n::t!("link.menu.goto_source.label"))
                            .on_hover_text(projekt_i18n::t!("link.menu.goto_source.tooltip"))
                            .clicked()
                        {
                            go = Some(of.0);
                        }
                        if ui
                            .button(projekt_i18n::t!("link.menu.goto_target.label"))
                            .on_hover_text(projekt_i18n::t!("link.menu.goto_target.tooltip"))
                            .clicked()
                        {
                            go = Some(to.0);
                        }
                    });
                });
            });
        let outside = ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !area.response.rect.contains(p))
        });
        if outside || ctx.input(|i| i.key_pressed(Key::Escape)) || unlink || go.is_some() {
            close = true;
        }
        if unlink
            && let Err(e) = apply(
                &mut self.project.history,
                Command::Disconnect {
                    from: of.clone(),
                    to: to.clone(),
                },
                None,
            )
        {
            self.notify(Level::Error, e);
        }
        if let Some(n) = go {
            self.go_at_node(n);
        }
        if close {
            self.menu_fil = None;
        }
    }

    /// Empty state of a project without nodes: starting gestures and examples. Never shown in the
    /// performance view, which replaces the editor.
    pub(super) fn state_empty(&mut self, ctx: &egui::Context) {
        if self.tab != Tab::Editor
            || self.performance.active
            || self.rect_editor.width() < 460.0
            || self.level().is_some()
        {
            return;
        }
        if self.project.history.graph().nodes().next().is_some() {
            return;
        }
        match help::state_empty(ctx, self.rect_editor, &self.examples, self.recent.entries(), &mut self.recent_existence) {
            Some(ChoiceEmpty::Example(p) | ChoiceEmpty::Recent(p)) => self.request_replacement(Replacement::Open(p)),
            Some(ChoiceEmpty::ForgetRecent(p)) => self.forget_recent(&p),
            Some(ChoiceEmpty::Library) => self.open_library(),
            Some(ChoiceEmpty::Open) => self.run(ctx, Act::Open),
            Some(ChoiceEmpty::ImportComponent) => self.run(ctx, Act::ImportFile),
            None => {}
        }
    }
}
