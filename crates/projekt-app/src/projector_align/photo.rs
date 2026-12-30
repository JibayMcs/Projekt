//! "Place on the photo": the other way to place the points of an aligned projector. With a camera
//! measurement of the output (see `crate::calibration::measurement`), the user chooses a vertex
//! of the model, then clicks the same place on the photo of the facade: the measurement gives the
//! projector pixel that lights it. The pair written is the same as one placed with the mouse on
//! the facade, so that both ways mix and correct each other.
//!
//! The photo keeps the gestures of the crosses: a press on a marker takes it, a press elsewhere
//! places the selected point, else the first one to place; the release writes, in one undo step.
//! A loupe follows the pointer, the wheel zooms.
//!
//! The measurements are listed and read off the interface thread.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Color32, ColorImage, Context, Event, FontId, Id, Key, Modifiers, MouseWheelUnit, PointerButton, Popup, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2};
use projekt_graph::projector_solve::AlignPoint;
use projekt_graph::structured_light::{CameraMap, PixelState, ProjectorMap, Refusal};
use projekt_graph::{Graph, NodeId, ParamValue};
use projekt_i18n::t;

use super::scene::Latest;
use super::status::Status;
use super::{Ask, Frame, Window, paint_number, point_color, points};
use crate::calibration::measurement::{self, Entry, Measurement};
use crate::screens::Screen;
use crate::theme;

/// The measurements of the project are listed again this often while the window is open.
const LISTED_EVERY: Duration = Duration::from_secs(2);
/// Longest side of the textures: a larger photo is shown reduced.
const TEXTURE_SIDE: usize = 4096;
const MAX_ZOOM: f32 = 16.0;
/// Zoom of one wheel notch.
const ZOOM_STEP: f32 = 1.25;
/// Side of the loupe (points).
const LOUPE: f32 = 176.0;
/// The loupe shows a camera pixel at least this large (points), and at least this many times
/// larger than the view does.
const LOUPE_MIN: f32 = 6.0;
const LOUPE_GAIN: f32 = 3.0;
/// A press on a marker that moves less than this (points) only selects its point.
const CLICK: f32 = 2.0;
/// Proportions of the measurement and of the node differing more than this are told.
const SHAPE_TOLERANCE: f64 = 0.01;

// ---------------------------------------------------------------------------------------------
// The measurements

/// A measurement ready to be shown and asked.
struct Loaded {
    map: CameraMap,
    inverse: ProjectorMap,
    /// The photo, plain then with the measured area, until they are textures.
    images: Option<[ColorImage; 2]>,
    textures: Option<[TextureHandle; 2]>,
    /// Camera pixels covered by the textures.
    covered: Vec2,
}

impl Loaded {
    fn new(measurement: Measurement) -> Self {
        let Measurement { map, photo, .. } = measurement;
        let step = photo.width.max(photo.height).div_ceil(TEXTURE_SIDE).max(1);
        let size = [photo.width / step, photo.height / step];
        let mut plain = Vec::with_capacity(size[0] * size[1]);
        let mut marked = Vec::with_capacity(size[0] * size[1]);
        for y in (0..size[1]).map(|y| y * step) {
            for x in (0..size[0]).map(|x| x * step) {
                let i = (y * photo.width + x) * 3;
                let color = Color32::from_rgb(photo.rgb[i], photo.rgb[i + 1], photo.rgb[i + 2]);
                plain.push(color);
                marked.push(match map.state(x, y) {
                    PixelState::Unlit => color,
                    PixelState::Saturated | PixelState::Incoherent => color.lerp_to_gamma(theme::WARNING, 0.6),
                    PixelState::Raw | PixelState::Interpolated => color.lerp_to_gamma(theme::OK, 0.3),
                });
            }
        }
        let inverse = map.inverse();
        let images = Some([plain, marked].map(|pixels| ColorImage::new(size, pixels)));
        let covered = vec2((size[0] * step) as f32, (size[1] * step) as f32);
        Self { map, inverse, images, textures: None, covered }
    }

    fn size(&self) -> Vec2 {
        vec2(self.map.width as f32, self.map.height as f32)
    }

    fn texture(&mut self, ctx: &Context, area: bool) -> Option<egui::TextureId> {
        if let Some(images) = self.images.take() {
            let options = TextureOptions { magnification: egui::TextureFilter::Nearest, ..TextureOptions::LINEAR };
            self.textures = Some(images.map(|image| ctx.load_texture("projector-align-photo", image, options)));
        }
        self.textures.as_ref().map(|t| t[usize::from(area)].id())
    }

    /// Camera position where a place (parts of the projector image) is seen.
    fn seen_at(&self, place: [f64; 2]) -> Option<[f64; 2]> {
        self.inverse.locate([place[0] * f64::from(self.map.projector[0]), place[1] * f64::from(self.map.projector[1])])
    }

    /// The place (parts of the projector image) that lights a camera position, or why the
    /// measurement cannot say.
    fn place(&self, at: [f64; 2]) -> Result<[f64; 2], String> {
        match self.map.locate(at) {
            Ok(p) => Ok(std::array::from_fn(|k| (p[k] / f64::from(self.map.projector[k])).clamp(0.0, 1.0))),
            Err(Refusal::OutsideProjector) => Err(t!("projector_align.photo.refused_outside")),
            Err(_) => Err(self.why_not(at)),
        }
    }

    fn why_not(&self, at: [f64; 2]) -> String {
        let pixel = |v: f64, size: usize| (v.max(0.0) as usize).min(size.saturating_sub(1));
        match self.map.state(pixel(at[0], self.map.width), pixel(at[1], self.map.height)) {
            PixelState::Unlit => t!("projector_align.photo.refused_unlit"),
            PixelState::Saturated => t!("projector_align.photo.refused_saturated"),
            PixelState::Incoherent => t!("projector_align.photo.refused_incoherent"),
            PixelState::Raw | PixelState::Interpolated => t!("projector_align.photo.refused_sparse"),
        }
    }
}

type Listing = (PathBuf, Vec<Entry>);
type Reading = (Entry, Result<Box<Loaded>, String>);

/// The measurements of the project, followed while the window is open.
pub struct Library {
    project: Option<PathBuf>,
    /// Names of the screens of the machine, in the order of the `screen` parameter of the outputs.
    screens: Vec<String>,
    scanner: Latest<PathBuf, Listing>,
    listed: Option<Listing>,
    asked: Option<(PathBuf, Instant)>,
    reader: Latest<Entry, Reading>,
    read: Option<Reading>,
}

impl Default for Library {
    fn default() -> Self {
        let list = |folder: PathBuf| {
            let entries = measurement::list(&folder);
            (folder, entries)
        };
        let load = |entry: Entry| {
            let loaded = measurement::load(&entry.path).map(|m| Box::new(Loaded::new(m)));
            (entry, loaded)
        };
        Self { project: None, screens: Vec::new(), scanner: Latest::new(list), listed: None, asked: None, reader: Latest::new(load), read: None }
    }
}

impl Library {
    /// Asks for the list of the measurements when it is old.
    fn follow(&mut self, ctx: &Context) {
        while let Some(listing) = self.scanner.poll() {
            self.listed = Some(listing);
        }
        while let Some(read) = self.reader.poll() {
            self.read = Some(read);
        }
        let folder = self.project.as_deref().and_then(measurement::folder);
        if self.listed.as_ref().is_some_and(|(of, _)| Some(of) != folder.as_ref()) {
            (self.listed, self.read) = (None, None);
        }
        let Some(folder) = folder else { return };
        if !self.scanner.is_busy() && self.asked.as_ref().is_none_or(|(of, at)| *of != folder || at.elapsed() >= LISTED_EVERY) {
            self.asked = Some((folder.clone(), Instant::now()));
            self.scanner.ask_only(folder);
        }
        ctx.request_repaint_after(if self.scanner.is_busy() || self.reader.is_busy() { Duration::from_millis(20) } else { LISTED_EVERY });
    }

    /// Asks for the measurement `entry` to be read, unless it is read already.
    fn want(&mut self, entry: &Entry) {
        if !self.reader.is_busy() && self.read.as_ref().is_none_or(|(e, _)| e != entry) {
            self.reader.ask_only(entry.clone());
        }
    }

    fn readable(&self) -> impl Iterator<Item = &Entry> {
        self.listed.iter().flat_map(|(_, entries)| entries).filter(|e| e.damaged.is_none())
    }

    /// The measurements of the outputs that show `render`, the newest first.
    fn of_outputs(&self, g: &Graph, render: Option<NodeId>) -> Vec<Entry> {
        let outputs = render.and_then(|r| output_screens(g, r, &self.screens));
        let mut list: Vec<Entry> = self.readable().filter(|e| outputs.as_ref().is_none_or(|names| names.contains(&e.output))).cloned().collect();
        list.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| a.name.cmp(&b.name)));
        list
    }
}

/// Names of the screens of the outputs showing `render`, directly or through other nodes. `None`
/// when they cannot be told: no output, or one whose screen is not chosen.
fn output_screens(g: &Graph, render: NodeId, screens: &[String]) -> Option<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for output in g.nodes().filter(|n| n.kind == "output.screen") {
        let mut waiting = vec![output.id];
        let mut seen = BTreeSet::new();
        while let Some(n) = waiting.pop() {
            if seen.insert(n) {
                waiting.extend(g.effective_inputs(n).into_values());
            }
        }
        if !seen.contains(&render) {
            continue;
        }
        let Some(ParamValue::Int(chosen)) = output.params.get("screen") else { return None };
        names.insert(screens.get(usize::try_from(chosen - 1).ok()?)?.clone());
    }
    (!names.is_empty()).then_some(names)
}

impl Window {
    /// The project and the screens of the machine: where the measurements are, and which ones are
    /// those of an output.
    pub fn set_calibration(&mut self, project: Option<&Path>, screens: &[Screen]) {
        if self.photos.project.as_deref() != project {
            self.photos.project = project.map(Path::to_path_buf);
        }
        if !self.photos.screens.iter().eq(screens.iter().map(|s| &s.name)) {
            self.photos.screens = screens.iter().map(|s| s.name.clone()).collect();
        }
    }

    /// Keeps the list of measurements up to date, while the window is open. The one read is
    /// released with the window: its photo and map are large.
    pub(super) fn follow_measurements(&mut self, ctx: &Context) {
        if self.is_open() {
            self.photos.follow(ctx);
        } else {
            self.photos.read = None;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// State of the window

/// A marker pressed, or a place being chosen.
#[derive(Debug, Clone, Copy)]
struct Drag {
    /// Index and vertex of the point moved.
    point: (usize, [f64; 3]),
    /// Camera position of the point minus that under the pointer.
    offset: [f64; 2],
    /// Where the press was, when it took a marker and has not moved yet.
    held: Option<Pos2>,
}

/// What the photo mode of an open window remembers.
pub struct Mode {
    on: bool,
    /// The window was maximized before the photo took its place.
    was_maximized: bool,
    /// Measurement chosen; else the newest.
    chosen: Option<PathBuf>,
    /// The measured area is tinted.
    area: bool,
    zoom: f32,
    /// Camera position in the middle of the view.
    center: Option<Vec2>,
    drag: Option<Drag>,
    refused: Option<String>,
    /// Where the photo was last drawn: its view and the camera position to screen transform.
    shown: Option<Shown>,
}

impl Default for Mode {
    fn default() -> Self {
        Self { on: false, was_maximized: false, chosen: None, area: true, zoom: 1.0, center: None, drag: None, refused: None, shown: None }
    }
}

/// The transform of the photo on the screen.
#[derive(Debug, Clone, Copy)]
struct Shown {
    view: Rect,
    /// Screen points per camera pixel.
    scale: f32,
    /// Camera position in the middle of the view.
    center: Vec2,
}

impl Shown {
    fn screen(&self, at: [f64; 2]) -> Pos2 {
        self.view.center() + (vec2(at[0] as f32, at[1] as f32) - self.center) * self.scale
    }

    fn camera(&self, p: Pos2) -> [f64; 2] {
        let q = self.center + (p - self.view.center()) / self.scale;
        [f64::from(q.x), f64::from(q.y)]
    }
}

/// Keeps the photo, of `size` camera pixels, in the view.
fn framed(view: Rect, size: Vec2, zoom: f32, center: Vec2) -> Shown {
    let scale = (view.width() / size.x).min(view.height() / size.y).max(1e-3) * zoom;
    let axis = |c: f32, size: f32, room: f32| {
        let half = room / scale / 2.0;
        if size <= 2.0 * half { size / 2.0 } else { c.clamp(half, size - half) }
    };
    Shown { view, scale, center: vec2(axis(center.x, size.x, view.width()), axis(center.y, size.y, view.height())) }
}

/// Splits the place of the model in two, for the model and the photo of proportions `ratio`: side
/// by side or one over the other, whichever shows the photo larger.
fn split(area: Rect, ratio: f32) -> (Rect, Rect) {
    let half = |v: f32| ((v - theme::GUTTER) / 2.0).max(1.0);
    let beside = half(area.width()).min(area.height() * ratio);
    let under = area.width().min(half(area.height()) * ratio);
    if beside >= under {
        let w = half(area.width());
        (Rect::from_min_size(area.min, vec2(w, area.height())), Rect::from_min_max(pos2(area.max.x - w, area.min.y), area.max))
    } else {
        let h = half(area.height());
        (Rect::from_min_size(area.min, vec2(area.width(), h)), Rect::from_min_max(pos2(area.min.x, area.max.y - h), area.max))
    }
}

/// The point the next press on an empty place moves: the selected one if it is to place, else the
/// first one to place, else the selected one.
fn target(list: &[AlignPoint], selected: &BTreeSet<usize>) -> Option<usize> {
    let waiting = |i: &usize| list.get(*i).is_some_and(|p| p.place.is_none() && !p.off);
    let chosen = || selected.iter().copied().find(|i| *i < list.len());
    selected.iter().copied().find(waiting).or_else(|| (0..list.len()).find(waiting)).or_else(chosen)
}

/// Date and time (UTC) of `seconds` since 1970, as year, month, day, hour, minute.
fn date(seconds: u64) -> (u64, u64, u64, u64, u64) {
    // Days to civil date, by eras of 400 years starting in March (Howard Hinnant).
    let days = seconds / 86_400 + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year_of_era = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day_of_year = day - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    (year, month, day, seconds % 86_400 / 3600, seconds % 3600 / 60)
}

/// When a measurement was made, and how long ago.
fn made(created: u64, now: u64) -> String {
    let (year, month, day, hour, minute) = date(created);
    let day = format!("{day:02}/{month:02}/{year}");
    let time = format!("{hour:02}:{minute:02}");
    let minutes = now.saturating_sub(created) / 60;
    let age = match minutes {
        0..=1 => t!("projector_align.photo.age_now"),
        2..=119 => t!("projector_align.photo.age_minutes", count = minutes),
        120..=2879 => t!("projector_align.photo.age_hours", count = minutes / 60),
        _ => t!("projector_align.photo.age_days", count = minutes / 1440),
    };
    t!("projector_align.photo.made", date = day, time = time, age = age)
}

// ---------------------------------------------------------------------------------------------
// The window

impl Frame<'_, '_> {
    /// The measurements offered for the node, and the one chosen.
    fn measurements(&self) -> (Vec<Entry>, Option<Entry>) {
        let g = self.env.history.graph();
        let list = self.library.of_outputs(g, points::render_of(g, self.state.node));
        let chosen = list.iter().find(|e| Some(&e.path) == self.state.photo.chosen.as_ref()).or(list.first()).cloned();
        (list, chosen)
    }

    pub(super) fn photo_on(&self) -> bool {
        self.state.photo.on
    }

    /// Where the model and the photo go in `area`, which is the model's alone outside the mode.
    pub(super) fn photo_split(&mut self, area: Rect) -> (Rect, Option<Rect>) {
        if !self.state.photo.on {
            return (area, None);
        }
        let ratio = match &self.library.read {
            Some((_, Ok(loaded))) => loaded.size().x / loaded.size().y,
            _ => 16.0 / 9.0,
        };
        let (model, photo) = split(area, ratio);
        (model, Some(photo))
    }

    fn set_photo(&mut self, on: bool) {
        let mode = &mut self.state.photo;
        mode.on = on;
        mode.drag = None;
        mode.refused = None;
        mode.shown = None;
        // Two views side by side need the room.
        if on {
            mode.was_maximized = self.state.maximized;
            self.state.maximized = true;
        } else {
            self.state.maximized = self.state.photo.was_maximized;
        }
    }

    /// The controls of the photo in the side column.
    pub(super) fn photo_section(&mut self, ui: &mut Ui) {
        let (list, chosen) = self.measurements();
        if list.is_empty() && !self.state.photo.on {
            if self.library.readable().next().is_some() {
                theme::window_section(ui, &t!("projector_align.photo.section"), false);
                theme::window_note(ui, &t!("projector_align.photo.other_output"));
            }
            return;
        }
        theme::window_section(ui, &t!("projector_align.photo.section"), false);
        let label = format!("{} {}", egui_phosphor::regular::CAMERA, t!("projector_align.photo.open"));
        let button = egui::Button::selectable(self.state.photo.on, label).frame_when_inactive(true);
        if ui.add(button).on_hover_text(t!("projector_align.photo.open_tooltip")).clicked() {
            self.set_photo(!self.state.photo.on);
        }
        if !self.state.photo.on {
            return;
        }
        let Some(chosen) = chosen else {
            theme::window_note(ui, &t!("projector_align.photo.gone"));
            return;
        };
        if list.len() > 1 {
            egui::ComboBox::from_id_salt("projector_align_measurement").width(ui.available_width()).truncate().selected_text(&chosen.name).show_ui(ui, |ui| {
                for e in &list {
                    if ui.selectable_label(e.path == chosen.path, &e.name).clicked() {
                        self.state.photo.chosen = Some(e.path.clone());
                        (self.state.photo.zoom, self.state.photo.center, self.state.photo.refused) = (1.0, None, None);
                    }
                }
            });
        } else {
            ui.add(egui::Label::new(&chosen.name).truncate());
        }
        theme::window_note(ui, &made(chosen.created, measurement::now()));
        theme::window_note(ui, &t!("projector_align.photo.redo_measure"));
        ui.checkbox(&mut self.state.photo.area, t!("projector_align.photo.area")).on_hover_text(t!("projector_align.photo.area_tooltip"));
        if self.state.photo.zoom > 1.0 && ui.button(t!("projector_align.photo.whole")).clicked() {
            (self.state.photo.zoom, self.state.photo.center) = (1.0, None);
        }
        let o = points::options(self.env.history.graph(), self.state.node);
        let [width, height] = chosen.projector;
        if (f64::from(width), f64::from(height)) != (o.width, o.height) {
            let ratio = f64::from(width) / f64::from(height.max(1)) / (o.width / o.height);
            let (text, color) = if (ratio - 1.0).abs() > SHAPE_TOLERANCE {
                (t!("projector_align.photo.shape", w = width, h = height, width = o.width, height = o.height), theme::WARNING)
            } else {
                (t!("projector_align.photo.resolution", w = width, h = height, width = o.width, height = o.height), theme::TEXT_SOFT)
            };
            ui.add(egui::Label::new(RichText::new(text).size(theme::TEXT_SMALL).color(color)).wrap());
        }
    }

    /// The photo, its markers, the gestures on it and the loupe.
    pub(super) fn photo_view(&mut self, ui: &mut Ui, view: Rect, list: &[AlignPoint], status: &Status, selected: &BTreeSet<usize>) {
        let ctx = ui.ctx().clone();
        let response = ui.interact(view, Id::unique("projector_align_photo"), Sense::click_and_drag());
        let painter = ui.painter_at(view);
        painter.rect_filled(view, theme::RADIUS_SMALL, theme::BACKGROUND_HOLLOW);
        self.state.photo.shown = None;
        let chosen = self.measurements().1;
        if let Some(entry) = &chosen {
            self.library.want(entry);
        }
        let say = |text: String, color: Color32| {
            let galley = painter.layout(text, FontId::proportional(theme::TEXT_BODY), color, view.width() - 2.0 * theme::SPACE_XL);
            painter.galley(view.center() - galley.size() / 2.0, galley, color);
        };
        let loaded = match (&chosen, &mut self.library.read) {
            (Some(entry), Some((read, result))) if read.path == entry.path => match result {
                Ok(loaded) => loaded,
                Err(e) => return say(e.clone(), theme::ERROR_TEXT),
            },
            (Some(_), _) => return say(t!("projector_align.photo.reading"), theme::TEXT_SOFT),
            (None, _) => return say(t!("projector_align.photo.gone"), theme::TEXT_SOFT),
        };
        let size = loaded.size();
        let mode = &mut self.state.photo;
        let mut shown = framed(view, size, mode.zoom, mode.center.unwrap_or(size / 2.0));

        // Wheel: zoom around the pointer. Right or middle drag: move.
        let hover = response.hover_pos().filter(|_| !Popup::is_any_open(&ctx));
        if let Some(p) = hover {
            let notches: f32 = ctx.input(|i| {
                i.events.iter().map(|e| match e {
                    Event::MouseWheel { unit, delta, .. } => delta.y / if *unit == MouseWheelUnit::Point { 40.0 } else { 1.0 },
                    _ => 0.0,
                })
                .sum()
            });
            if notches != 0.0 {
                let under = shown.camera(p);
                mode.zoom = (mode.zoom * ZOOM_STEP.powf(notches)).clamp(1.0, MAX_ZOOM);
                let scale = framed(view, size, mode.zoom, size / 2.0).scale;
                let center = vec2(under[0] as f32, under[1] as f32) - (p - view.center()) / scale;
                shown = framed(view, size, mode.zoom, center);
                mode.center = Some(shown.center);
            }
        }
        if response.dragged_by(PointerButton::Secondary) || response.dragged_by(PointerButton::Middle) {
            shown = framed(view, size, mode.zoom, shown.center - response.drag_delta() / shown.scale);
            mode.center = Some(shown.center);
        }
        mode.shown = Some(shown);

        if let Some(texture) = loaded.texture(&ctx, mode.area) {
            let image = Rect::from_min_max(shown.screen([0.0, 0.0]), shown.screen([f64::from(loaded.covered.x), f64::from(loaded.covered.y)]));
            painter.image(texture, image, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        }

        // The markers: the points that the camera sees.
        let markers: Vec<(usize, [f64; 2])> = list.iter().enumerate().filter_map(|(i, p)| Some((i, loaded.seen_at(p.place?)?))).collect();

        // The gesture.
        let (pos, pressed, down, escape) = ctx.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.button_pressed(PointerButton::Primary),
                i.pointer.button_down(PointerButton::Primary),
                i.key_pressed(Key::Escape),
            )
        });
        if pressed
            && let Some(p) = hover.filter(|p| view.contains(*p))
        {
            mode.refused = None;
            let near = |m: &&(usize, [f64; 2])| shown.screen(m.1).distance(p) <= theme::HANDLE_RADIUS + theme::HANDLE_RING_GAP;
            let taken = markers.iter().filter(near).min_by(|a, b| shown.screen(a.1).distance(p).total_cmp(&shown.screen(b.1).distance(p))).copied();
            mode.drag = match taken {
                Some((i, at)) => {
                    self.shared.lock().select(self.state.node, BTreeSet::from([i]));
                    let under = shown.camera(p);
                    Some(Drag { point: (i, list[i].model), offset: [at[0] - under[0], at[1] - under[1]], held: Some(p) })
                }
                None => target(list, selected).map(|i| {
                    self.shared.lock().select(self.state.node, BTreeSet::from([i]));
                    Drag { point: (i, list[i].model), offset: [0.0; 2], held: None }
                }),
            };
            if mode.drag.is_none() {
                mode.refused = Some(t!("projector_align.photo.no_point"));
            }
        }
        // The point was removed or given another vertex meanwhile.
        if mode.drag.is_some_and(|d| list.get(d.point.0).is_none_or(|p| p.model != d.point.1)) || escape {
            mode.drag = None;
        }
        if let (Some(drag), Some(p)) = (&mut mode.drag, pos)
            && drag.held.is_some_and(|from| from.distance(p) > CLICK)
        {
            drag.held = None;
        }
        let aimed = |drag: Option<Drag>, p: Pos2| {
            let under = shown.camera(p);
            let offset = drag.map_or([0.0; 2], |d| d.offset);
            [under[0] + offset[0], under[1] + offset[1]]
        };
        let mut placed = None;
        if !down
            && let Some(drag) = mode.drag.take()
            && drag.held.is_none()
            && let Some(p) = pos
        {
            // Released outside the view: given up.
            if view.contains(p) {
                match loaded.place(aimed(Some(drag), p)) {
                    Ok(place) => placed = Some((drag.point.0, place)),
                    Err(why) => mode.refused = Some(why),
                }
            }
        }

        for (i, at) in &markers {
            let moving = mode.drag.filter(|d| d.point.0 == *i && d.held.is_none());
            let q = match (moving, pos) {
                (Some(d), Some(p)) => shown.screen(aimed(Some(d), p)),
                _ => shown.screen(*at),
            };
            if view.contains(q) {
                paint_number(&painter, q, *i, point_color(&list[*i], status.suspect() == Some(*i)), selected.contains(i));
            }
        }

        let mut lines = Vec::new();
        match mode.drag.map(|d| d.point.0).or_else(|| target(list, selected)) {
            Some(i) => lines.push((t!("projector_align.photo.click", point = i + 1), theme::ACCENT)),
            None => lines.push((t!("projector_align.photo.no_point"), theme::ACCENT)),
        }
        if let Some(why) = &mode.refused {
            lines.push((why.clone(), theme::WARNING));
        }
        theme::paint_overlay(&painter, view.left_top() + vec2(theme::SPACE_M, theme::SPACE_M), view.width() - 2.0 * theme::SPACE_M, &lines);

        // The loupe, while the pointer is over the photo or holds a place.
        let looked = if mode.drag.is_some() { pos.filter(|p| view.contains(*p)) } else { hover };
        if let Some(p) = looked {
            loupe(&ctx, &painter, loaded, shown, p, aimed(mode.drag, p), mode.area);
        }

        if let Some((i, place)) = placed {
            self.edit(points::on_point(list, i, |p| p.place = Some(place)));
            ctx.request_repaint();
        }
        if hover.is_some() {
            self.photo_keys(&ctx, list, selected);
        }
    }

    /// The keys of the window while the pointer is over the photo.
    fn photo_keys(&mut self, ctx: &Context, list: &[AlignPoint], selected: &BTreeSet<usize>) {
        if ctx.text_edit_focused() {
            return;
        }
        let (redo, undo, delete) = ctx.input_mut(|i| {
            let redo = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y);
            (redo, i.consume_key(Modifiers::COMMAND, Key::Z), i.consume_key(Modifiers::NONE, Key::Delete))
        });
        let done = if redo {
            self.env.history.redo()
        } else if undo {
            self.env.history.undo()
        } else {
            Ok(None)
        };
        self.errors.extend(done.err().map(|e| e.to_string()));
        if delete && !selected.is_empty() {
            self.answer(Ask::Remove(selected.clone()), list);
        }
    }
}

/// An enlarged view around the pointer: `at` is the camera position it aims at.
fn loupe(ctx: &Context, painter: &egui::Painter, loaded: &mut Loaded, shown: Shown, pointer: Pos2, at: [f64; 2], area: bool) {
    let view = shown.view;
    let side = LOUPE.min(view.width() / 2.0).min(view.height() / 2.0);
    let gap = theme::SPACE_2XL;
    // Beside the pointer, on the side that has the room.
    let x = if pointer.x + gap + side <= view.right() { pointer.x + gap } else { pointer.x - gap - side };
    let y = if pointer.y + gap + side <= view.bottom() { pointer.y + gap } else { pointer.y - gap - side };
    let frame = Rect::from_min_size(pos2(x, y), Vec2::splat(side));
    let scale = (shown.scale * LOUPE_GAIN).max(LOUPE_MIN);
    let aimed = vec2(at[0] as f32, at[1] as f32);
    painter.rect_filled(frame, theme::RADIUS_SMALL, theme::BACKGROUND_HOLLOW);
    if let Some(texture) = loaded.texture(ctx, area) {
        let image = Rect::from_min_size(frame.center() - aimed * scale, loaded.covered * scale);
        painter.with_clip_rect(frame.intersect(view)).image(texture, image, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
    }
    let place = loaded.place(at);
    let color = if place.is_ok() { theme::OK } else { theme::WARNING };
    // A cross open in its middle: the place aimed at stays visible.
    let (center, hole) = (frame.center(), theme::SPACE_XS);
    for d in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
        let arm = [center + d * hole, center + d * (side / 4.0)];
        painter.line_segment(arm, Stroke::new(theme::STROKE_STRONG + theme::HANDLE_HALO, Color32::from_black_alpha(200)));
        painter.line_segment(arm, Stroke::new(theme::STROKE_STRONG, color));
    }
    painter.rect_stroke(frame, theme::RADIUS_SMALL, Stroke::new(theme::STROKE_STRONG, color), StrokeKind::Outside);
    let text = match place {
        Ok(p) => {
            let pixel: [f64; 2] = std::array::from_fn(|k| p[k] * f64::from(loaded.map.projector[k]));
            t!("projector_align.photo.pixel", x = format!("{:.0}", pixel[0]), y = format!("{:.0}", pixel[1]))
        }
        Err(_) => t!("projector_align.photo.not_measured"),
    };
    let galley = painter.layout_no_wrap(text, FontId::proportional(theme::TEXT_SMALL), color);
    let band = Rect::from_min_size(frame.left_bottom() - vec2(0.0, galley.size().y), vec2(side, galley.size().y));
    painter.rect_filled(band, theme::RADIUS_SMALL, theme::OVERLAY);
    painter.galley(pos2(band.center().x - galley.size().x / 2.0, band.min.y), galley, color);
}

#[cfg(test)]
#[path = "photo_tests.rs"]
mod tests;
