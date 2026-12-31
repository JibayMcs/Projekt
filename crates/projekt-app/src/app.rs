//! eframe interface: node editor, parameters panel, viewer, status bar,
//! output window and files.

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
use projekt_graph::arrange;
use projekt_graph::{ParamKind, Ableton, Command, CommentKind, Graph, NodeId, ParamDef, PathKind, ParamValue, PortType, registry, resolution};
use projekt_link::{Control, LinkHandle, SLOTS};

mod ui;
#[cfg(test)]
mod closing_tests;
#[cfg(test)]
mod ui_bench;

use ui::{FilMenu, SourceTransport};

use crate::help;
use crate::previews::Previews;
use crate::library;
use crate::catalog::Catalog;
use crate::code_editor;
use crate::code_window::{self, CodeWindows};
use crate::comments::{self, CommentsState};
use crate::curves::ChannelHistory;
use crate::clipboard::{self, Clipboard};
use crate::search;
use crate::screens::{self, Screen};
use crate::gui_test;
use crate::gpu;
use crate::binding;
use crate::expression_field;
use crate::mcp::{self, McpHost, Mcp};
use crate::layout::Layout;
use crate::preview_modes::{self, FirstImages, PERIOD_PREVIEWS, PreviewMode, PreviewSettings, Situation};
use crate::master::{self, Effect, Remote, SceneArrival, SceneRequest};
use crate::project::{Configuration, DocumentSession, Project, SceneDraft, SceneDrafts, SessionCopy, put_scene, same_target, save_document, save_modified};
use crate::recent::{self, Recent, RowAction};
use crate::sync::{self, Mirror, apply};
use crate::theme;
use projekt_audio::DeviceKind;
use crate::file_dialogs::{self, Outcome, Pending, Request};
use crate::toasts::{Level, Toasts};
use projekt_i18n::Preference;
use crate::view::{self, Search, View};

const AUTOSAVE: Duration = Duration::from_secs(3);

/// Age from which a temporary file of Projekt belongs to no running instance (a write lasts a moment).
const STALE_TEMPORARY_AGE: Duration = Duration::from_secs(3600);
/// Longest wait for the pointer position after files are dropped.
const DROP_POINTER_WAIT: Duration = Duration::from_millis(300);

pub fn launch(path: Option<PathBuf>, mcp: bool, without_update: bool) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: crate::icon::apply(ViewportBuilder::default().with_title("Projekt").with_inner_size([1400.0, 860.0])),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: {
            let mut wgpu = gpu::configuration_eframe();
            // Surface presentation according to the remembered frame rate limit (see `frame_rate`).
            wgpu.surface = Configuration::standard().limit_frame_rate().surface();
            wgpu
        },
        ..Default::default()
    };
    let result = eframe::run_native(
        "Projekt",
        options,
        Box::new(move |cc| {
            let rs = cc.wgpu_render_state.clone().ok_or(projekt_i18n::t!("error.render.wgpu_unavailable"))?;
            // The interface device: uncaptured GPU errors are logged, never fatal (see projekt_engine::gpu_errors).
            projekt_engine::gpu_errors::install_error_handler(&rs.device);
            crate::theme::apply(&cc.egui_ctx);
            // Visual bench only (`PROJEKT_GUI_TEST=1`): clipped, overlapping and out-of-window elements.
            crate::gui_test::install_detector(&cc.egui_ctx);
            Ok(Box::new(App::new(rs, path, mcp, without_update, cc.egui_ctx.clone())))
        }),
    )
    .map_err(|e| e.to_string());
    // Update installed: the new version starts once the UI is destroyed, so its
    // ports (MCP, Projekt Link) are free.
    if let Err(e) = crate::update::restart_if_request() {
        eprintln!("update: {e}");
    }
    result
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Editor,
    Viewer,
}

enum Act {
    New,
    /// Opens the "Exporter la vidéo…" window.
    ExportVideo,
    Open,
    /// Opens a project of the recent list (same path as Open).
    OpenRecent(PathBuf),
    /// Removes one project from the recent list, without opening it.
    ForgetRecent(PathBuf),
    /// Empties the recent list.
    ClearRecent,
    Save,
    SaveUnder,
    Undo,
    Redo,
    /// Opens or closes the window of an output node.
    ToggleOutput(NodeId),
    /// Fullscreen of one output (on the screen of its `screen` parameter).
    FullscreenOutput(NodeId),
    /// Fullscreen of all open outputs (F11), or of the first one.
    Fullscreen,
    OpenOutputs,
    /// Screen of an output: 0 = the window's own, n = n-th detected screen.
    ChooseScreen(NodeId, i32),
    Redetect,
    /// Opens the multi-projector assistant for a texture node.
    Projectors(NodeId),
    Group,
    Ungroup,
    /// Arranges the selection, or the displayed level if nothing is selected (Ctrl+R).
    Arrange,
    /// Shows a component (`None`: the root).
    Level(Option<NodeId>),
    ExportComponent(NodeId),
    SaveComponent(NodeId),
    Import(PathBuf),
    ImportFile,
    Resolution([u32; 2]),
    Copy,
    Cut,
    Paste,
    Duplicate,
    AllSelect,
    Wrap,
    AddComment(CommentKind),
    Frame,
    All,
    Help,
    /// Help, "Check for updates".
    SearchUpdate,
    /// Pauses the project animation (Space).
    TogglePause,
    /// Audio player: play, pause, seek to a position (seconds).
    PlayerPlayback(NodeId),
    PlayerPause(NodeId),
    PlayerGo(NodeId, f32),
    /// Adds a node of this type at the center of the editor (double-click in the library).
    AddNode(String),
    /// Opens the node library and search (Ctrl+B).
    Library,
    /// Shows the project tree (Ctrl+E).
    TreeDisplayed,
    /// Creates the game panel from the performance view (confirmed there). The one documented
    /// exception to the lock: it adds a panel, never a node or a link, so it is not in
    /// `changes_structure`.
    CreateGamePanel,
}

impl Act {
    /// True if the action edits the graph, or replaces the project: refused in the performance view.
    fn changes_structure(&self) -> bool {
        matches!(
            self,
            Act::New
                | Act::Open
                | Act::OpenRecent(_)
                | Act::Undo
                | Act::Redo
                | Act::Group
                | Act::Ungroup
                | Act::Arrange
                | Act::Import(_)
                | Act::ImportFile
                | Act::Resolution(_)
                | Act::Cut
                | Act::Paste
                | Act::Duplicate
                | Act::Wrap
                | Act::AddComment(_)
                | Act::AddNode(_)
                | Act::Projectors(_)
        )
    }
}

/// The mapping mode writes the graph (handles, arrows, undo in the output window): it is off while
/// the performance view locks the graph.
fn mapping_allowed(performance_active: bool) -> bool {
    !performance_active
}

const PROJECT_EXTENSION: &str = "projekt";
const DEFAULT_PROJECT_NAME: &str = "projet.projekt";

fn project_request(title: String) -> Request {
    Request::new(title)
        .filter(projekt_i18n::t!("file.dialog.projects"), &[PROJECT_EXTENSION])
        .filter(projekt_i18n::t!("file.dialog.all"), &["*"])
}

fn component_request(title: String) -> Request {
    Request::new(title)
        .filter(projekt_i18n::t!("file.dialog.components"), &[projekt_graph::component::EXTENSION])
        .filter(projekt_i18n::t!("file.dialog.all"), &["*"])
}

/// Project resolutions offered in the Output menu.
const RESOLUTIONS: [[u32; 2]; 4] = [[1280, 720], [1920, 1080], [2560, 1440], [3840, 2160]];

struct Dialog {
    open: bool,
    path: String,
    /// Action resumed after a successful "Save as" (started from the confirmation).
    then: Option<Replacement>,
}

/// Destructive action waiting for the user's decision (modified project).
enum Replacement {
    New,
    Open(PathBuf),
    /// Closing the main window, hence the application.
    Close,
}

/// Answer to the unsaved changes question.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    Save,
    Discard,
    Cancel,
}

/// Window of an `output.screen` node (one per node).
#[derive(Default, Clone, Copy)]
struct WindowOutput {
    open: bool,
    fullscreen: bool,
}

/// What the path chosen in the system file explorer is for.
enum FileChoice {
    OpenProject,
    /// `then`: action resumed after a successful save (started from the confirmation).
    SaveProject { then: Option<Replacement> },
    ExportComponent(NodeId),
    ImportComponent,
    /// "Browse..." button of the typed path windows: only fills their field.
    ProjectField,
    ComponentField,
}

/// Path requested to export a component (`Some`) or import a file (`None`).
struct ComponentDialog {
    exported: Option<NodeId>,
    path: String,
}

pub struct App {
    /// MIDI Learn service (right-click on a setting > "Learn MIDI").
    midi_learn: crate::midi_learn::MidiLearn,
    rs: RenderState,
    config: Configuration,
    /// Edited document: the open project, or the file of the scene loaded by the Master.
    project: Project,
    /// Main project (path, scene table, slot names, autosave) set aside while
    /// a scene is loaded; `None` until a scene has been loaded.
    main: Option<Project>,
    mirror: Mirror,
    engine: Engine,
    previews: Previews,
    tab: Tab,
    selection: Vec<NodeId>,
    /// Selection set by the application (Ctrl+A, paste): the editor cannot do it.
    selection_manual: Vec<NodeId>,
    selection_editor: Vec<NodeId>,
    target_view: Option<TSTransform>,
    animation_view: view::AnimationView,
    /// Previews of non-output nodes: instant, graph revision, nodes and thumbnail width
    /// of the last update (they are only recomputed at a limited rate).
    previews_maj: Instant,
    previews_revision: u64,
    previews_nodes: Vec<NodeId>,
    previews_widths: Vec<u32>,
    /// `preview_modes::content_key` of the graph, with the revision it was computed at.
    content: (u64, u64),
    /// [`App::content`] key of the last update of the previews: a new one redoes all thumbnails.
    previews_content: u64,
    /// Visible previews still waiting for their first image.
    first_images: FirstImages,
    /// `PROJEKT_PREVIEWS=all`: old behavior (everything evaluated every frame, full-resolution
    /// textures), to compare `PROJEKT_PROFILE=1` measurements.
    previews_all: bool,
    curves: ChannelHistory,
    comments: CommentsState,
    help: bool,
    /// Code windows of the code nodes (docked in the editor, or detached).
    code_windows: CodeWindows,
    /// Editors of the phrases of the `texture.subtitles` nodes.
    subtitles: crate::subtitles_editor::Editors,
    /// Framing window of the 3D cameras (flight, orbit, viewpoints, keys).
    framing: crate::framing::Framing,
    /// Mapping mode on an output window (handles over the image, never in the image).
    mapping: crate::mapping::Mapping,
    /// Discreet notifications (errors, confirmations).
    toasts: Toasts,
    /// UI layout (panel widths, left tab), remembered.
    mep: Layout,
    mep_saved: Layout,
    catalog: Catalog,
    /// Transport source chosen in the toolbar (`None`: automatic).
    source_transport: Option<SourceTransport>,
    /// Position being dragged on the audio player bar (node, seconds).
    seek: Option<(NodeId, f32)>,
    menu_fil: Option<FilMenu>,
    /// Examples offered by the empty state.
    examples: Vec<(String, PathBuf)>,
    /// Recent projects, remembered in the configuration folder (File menu, empty state).
    recent: Recent,
    /// Whether the files of the recent list exist, cached between frames.
    recent_existence: recent::Existence,
    /// Last cursor position in the editor (file drops carry none).
    last_cursor: Option<Pos2>,
    gesture: u64,
    fps: f32,
    time_rendered_ms: f32,
    /// CPU time of the last whole frames (see `performance`).
    frame_times: projekt_engine::RollingTimes,
    /// Chosen frame rate limit (toolbar, remembered).
    limit_frame_rate: crate::frame_rate::FrameLimit,
    /// Limit applied to the wgpu surface (to reconfigure it only on change).
    limit_surface: crate::frame_rate::FrameLimit,
    /// Instant of the last graph evaluation (rate bound, see `ui`).
    last_evaluation: Instant,
    dialog: Option<Dialog>,
    confirmation: Option<Replacement>,
    /// Why the save asked from the confirmation failed, shown in it.
    confirmation_error: Option<String>,
    /// The application closes: decided by the user, or restart after an update. No more question.
    quitting: bool,
    /// The user chose to close without saving: the draft of the scene goes too.
    changes_discarded: bool,
    /// Number of unsaved changes questions asked: each one opens as a new window, above the
    /// windows used since the last one (the calibration one).
    questions: u32,
    /// Updates: check, banner, installation.
    maj: crate::update::Controller,
    /// Language chosen in the menu (applied at the next start, see `crate::language`).
    language_preference: Preference,
    /// Question « enregistrer avant d'installer ? » en attente.
    maj_confirmation: bool,
    search_menu: Search,
    search_tab: Option<(Pos2, Search)>,
    /// Lasso of the editor (right drag on the empty graph).
    lasso: view::Lasso,
    /// What the node editor keeps from one frame to the next.
    node_cache: view::NodeCache,
    transform: TSTransform,
    rect_editor: Rect,
    /// Vertical range under the tabs row, recorded by the central panel every frame.
    rect_work_y: Option<egui::Rangef>,
    /// Channel choice offered where a wire from a Channels output was dropped on a parameter row.
    channel_menu: Option<ChannelMenu>,
    outputs: BTreeMap<NodeId, WindowOutput>,
    screens: Vec<Screen>,
    component_dialog: Option<ComponentDialog>,
    /// Multi-projector assistant dialog.
    projectors: crate::projectors::ProjectorsDialog,
    /// Name being typed in the panel (node, text), applied on focus loss.
    renaming: Option<(NodeId, String)>,
    /// Expressions being typed in the parameters panel.
    expressions: expression_field::Drafts,
    /// Frame everything as soon as the editor is displayed (at launch, after a level change).
    frame_all: bool,
    /// Automatic framing in progress: editor area used and remaining frames. While the
    /// window layout settles (panels placed after the first frame), an area
    /// change restarts the framing; a user action stops it.
    framing_auto: Option<(egui::Rect, u32)>,
    last_backup: Instant,
    adapter: String,
    /// Projekt Link receiver (`None` if the port could not be opened, see `binding_error`).
    binding: Option<LinkHandle>,
    binding_error: Option<String>,
    /// Built-in MCP server (`None` if disabled or if its port is busy, see the message).
    mcp: Option<Mcp>,
    /// Ports ("MCP", "Projekt Link") held by another Projekt instance: the status bar
    /// reports it as long as the instance runs.
    ports_occupied: Vec<&'static str>,
    /// Master commands and session state (fade to black, loaded scene, message).
    remote: Remote,
    /// Scene being read in the background.
    loading_scene: Option<SceneRequest>,
    /// Documents open now: what a late answer (scene read, file explorer) is checked against.
    session: DocumentSession,
    /// Automatic copy of the loaded scene, apart from the autosave of the main project.
    scene_drafts: SceneDrafts,
    last_scene_backup: Instant,
    /// Drafts of a previous run offered to the user, the first one on screen.
    scene_offers: Vec<SceneDraft>,
    /// Session copies of ended runs offered at startup, the first one on screen.
    session_offers: Vec<SessionCopy>,
    /// Audio diagnostic being built in the background, copied to the clipboard when it arrives.
    pending_audio_diagnostic: Option<Receiver<String>>,
    /// "Ableton" window (slots and scenes) open.
    window_ableton: bool,
    /// "Performance" window (GPU cost per node) open.
    window_performance: bool,
    /// GPU cost badge on each node (View menu).
    show_costs: bool,
    /// Ableton settings being edited in the window, applied by "Apply".
    ableton_edit: Option<Ableton>,
    /// "Parcourir..." of a scene of the Ableton window: scene index, documents open at the time,
    /// and the explorer open.
    ableton_browse: Option<(usize, DocumentSession, Pending)>,
    /// Keyboard and mouse state read by the `channels.keyboard` and `channels.mouse` nodes.
    channel_input: crate::channels_input::ChannelInput,
    /// Audio input devices offered by the audio analysis panel, and their refresh.
    /// Devices offered by `audio.analysis`, with their category (played sound or input).
    audio_devices: Vec<(String, projekt_audio::DeviceKind)>,
    /// Since when each `audio.analysis` node has been capturing an open device without sound.
    silences: crate::audio_diagnostics::Silences,
    devices_maj: Option<Instant>,
    /// Test helpers (`PROJEKT_GUI_TEST=1`): header positions written for the visual bench.
    gui_test: Option<gui_test::Positions>,
    /// Per-frame cost measurement (`PROJEKT_PROFILE=1`): evaluation, previews, editor, frame.
    profile: Option<gui_test::Profile>,
    /// Node editor duration of the frame (ms), for the profile.
    ms_editor: f64,
    /// Preview mode, and project time (frozen during the pause).
    settings: PreviewSettings,
    /// Previews pinned in real time (animated in every mode except "All", which already animates everything).
    pinned: BTreeSet<NodeId>,
    /// Node hovered in the editor on the last frame (hover preview).
    hover: Option<NodeId>,
    /// Animated previews of the last update (a new list restarts the update).
    previews_animated: BTreeSet<NodeId>,
    /// Recherche de l'arborescence (panneau de gauche).
    search_tree: String,
    /// Pinned node: the parameters panel keeps it, whatever the selection.
    fixed: Option<NodeId>,
    /// Node to select and frame as soon as the requested level is displayed.
    focus_after: Option<NodeId>,
    /// Zoom transition to play at the next framing: `true` when entering a component,
    /// `false` when leaving it.
    transition: Option<bool>,
    /// Largest node id seen: a larger node is a new node (it takes the focus).
    max_id_known: u64,
    /// "Browse..." dialog in progress: nodes and parameter that get the chosen path, and documents
    /// open at the time.
    browse: Option<(Vec<NodeId>, String, DocumentSession, Pending)>,
    /// Dropped files waiting for the pointer position (none is known during the drag), and since
    /// when.
    pending_drop: Option<(Vec<PathBuf>, Instant)>,
    /// System file explorer in progress for a project or a component file, and documents open when
    /// it was asked.
    file_choice: Option<(FileChoice, DocumentSession, Pending)>,
    /// Test helpers: tree rows and "Up" button of the last frame.
    lines_tree: Vec<(NodeId, String, Rect)>,
    rect_up: Option<Rect>,
    /// Ableton state of the tool bar, for the test scenarios (its text follows the state).
    rect_ableton: Option<Rect>,
    /// "Audio source" list of the panel, captured for the test helper (`None` outside tests).
    rect_source_audio: Option<Rect>,
    /// Presets and cues: player and window.
    cues: crate::cues_panel::CuePanel,
    /// Surfaces of `texture.surfaces` in the parameters panel.
    surfaces_panel: crate::surfaces_panel::SurfacesPanel,
    /// Control panels: window, edit and play.
    panels: crate::panels::PanelsWindow,
    /// "Calibrate with a camera" window, and its projection over an output screen.
    calibration: crate::calibration::Calibration,
    /// Performance view (F10): plays the set in place of the graph editor.
    performance: crate::performance_view::PerformanceView,
    /// "Exporter la vidéo…" window (offline export in a background thread).
    export_window: crate::export_window::ExportWindow,
    /// "Calculer la profondeur" window (video and image nodes).
    depth_window: crate::depth_window::DepthWindow,
}

/// Answer to the question about unsaved work left by an ended run.
enum DraftAnswer {
    Recover,
    Discard,
    Later,
}

/// Window of that question; `None` as long as it is not answered.
fn draft_question(ctx: &egui::Context, id: &str, title: String, message: String, later_tooltip: String) -> Option<DraftAnswer> {
    use projekt_i18n::t;
    let mut answer = None;
    let shown = theme::Floating::dialog(id, title).show(ctx, |ui| {
        ui.add(egui::Label::new(message).wrap());
        theme::window_actions(ui, |ui| {
            if theme::button_primary(ui, true, &t!("dialog.scene_draft.recover")).clicked() {
                answer = Some(DraftAnswer::Recover);
            }
            if ui.button(t!("dialog.scene_draft.discard")).clicked() {
                answer = Some(DraftAnswer::Discard);
            }
            if ui.button(t!("dialog.scene_draft.later")).on_hover_text(later_tooltip).clicked() {
                answer = Some(DraftAnswer::Later);
            }
        });
    });
    answer.or(shown.closed.then_some(DraftAnswer::Later))
}

impl App {
    fn new(rs: RenderState, path: Option<PathBuf>, mcp_active: bool, without_update: bool, ctx: egui::Context) -> Self {
        Self::with_config(rs, Configuration::standard(), path, mcp_active, without_update, LinkHandle::start(), ctx)
    }

    /// The application on the configuration folder `config`, with the Projekt Link receiver `link`.
    fn with_config(
        rs: RenderState,
        mut config: Configuration,
        path: Option<PathBuf>,
        mcp_active: bool,
        without_update: bool,
        link: std::io::Result<LinkHandle>,
        ctx: egui::Context,
    ) -> Self {
        let limit_frame_rate = config.limit_frame_rate();
        // Update check: background thread, never blocking (see `update`).
        let mut maj = crate::update::Controller::standard(config.folder().to_path_buf());
        maj.at_startup(without_update);
        let language_preference = Preference::load(config.folder());
        let calibration = crate::calibration::Calibration::new(config.folder());
        let mut warnings = vec![];
        // Message about a recovered session with unsaved changes: always shown as a warning.
        let recovery: Option<String>;
        let mut recent = config.recent();
        // Before the session is read or written: another running instance may own it.
        warnings.extend(config.claim_session());
        // Temporary files left by a run that ended abruptly: nothing running writes them anymore.
        config.remove_stale_temporary_files(STALE_TEMPORARY_AGE);
        let project = match path.map(|c| (c.exists(), Project::open_or_create(&c))) {
            Some((existed, Ok(p))) => {
                // Opened from the command line: an existing file goes to the recent list too. A
                // file created here is added on its first save (see `save`).
                if let Some(file) = p.path.as_ref().filter(|_| existed) {
                    recent.push(file, &std::env::current_dir().unwrap_or_default());
                    if let Err(e) = config.remember_recent(&recent) {
                        warnings.push(e);
                    }
                }
                // The previous session is kept before the autosave is rewritten, see `session_before`.
                let (p, session) = config.session_before(p);
                recovery = session.clone();
                warnings.extend(session);
                p
            }
            opening => {
                if let Some((_, Err(e))) = opening {
                    warnings.push(e);
                }
                let (p, warning) = config.load_session();
                recovery = warning.clone().filter(|_| p.modified());
                warnings.extend(warning);
                p
            }
        };
        // Ports held by another Projekt instance: always shown in the status bar.
        let mut ports_occupied: Vec<&'static str> = vec![];
        let (binding, binding_error) = match link {
            Ok(l) => (Some(l), None),
            Err(e) => {
                let text = master::message_error_binding(projekt_link::port_from_env(), &e);
                if e.kind() == std::io::ErrorKind::AddrInUse {
                    ports_occupied.push("Link");
                    println!("{text}");
                }
                warnings.push(text.clone());
                (None, Some(text))
            }
        };
        // Wake-up goes through the UI context: an MCP request restarts the loop even if
        // the window is minimized or hidden (see `logic`).
        let mcp = if mcp_active {
            match mcp::launch_with_wakeup(projekt_mcp::default_port(), std::sync::Arc::new(move || ctx.request_repaint())) {
                Ok(m) => Some(m),
                Err(e) => {
                    if e.starts_with(&mcp::prefix_other_instance()) {
                        ports_occupied.push("MCP");
                    }
                    warnings.push(e);
                    None
                }
            }
        } else {
            None
        };
        file_dialogs::probe();
        let mut toasts = Toasts::default();
        for a in &warnings {
            let level = if recovery.as_ref() == Some(a) { Level::Warning } else { Level::guess(a) };
            toasts.push(level, a.clone(), Instant::now());
        }
        if let Some(message) = config.take_unfinished_recordings() {
            toasts.push(Level::Warning, message, Instant::now());
        }
        let mep = config.layout();
        let engine = Engine::new(rs.device.clone(), rs.queue.clone());
        let info = rs.adapter.get_info();
        crate::journal::session_header(&format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type), project.path.as_deref());
        // Mode: `PROJEKT_PREVIEW` variable (session only), else the configuration, else "On hover".
        let mode = std::env::var("PROJEKT_PREVIEW")
            .ok()
            .and_then(|v| PreviewMode::from_name(&v))
            .or_else(|| config.mode_preview().and_then(|v| PreviewMode::from_name(&v)))
            .unwrap_or_default();
        let mut panels = crate::panels::PanelsWindow::default();
        let performance = crate::performance_view::PerformanceView::restore(config.performance_view(), &mut panels);
        let scene_drafts = SceneDrafts::new(&config);
        let scene_offers = scene_drafts.find(project.path.as_deref(), None);
        // The visual bench is never asked anything.
        let session_offers = if crate::gui_test::enabled() { vec![] } else { config.session_copies() };
        Self {
            adapter: format!("{} ({:?})", info.name, info.backend),
            midi_learn: Default::default(),
            rs,
            config,
            project,
            main: None,
            mirror: Mirror::new(),
            engine,
            previews: Previews::default(),
            tab: Tab::Editor,
            selection: vec![],
            selection_manual: vec![],
            selection_editor: vec![],
            target_view: None,
            animation_view: view::AnimationView::default(),
            previews_maj: Instant::now(),
            previews_revision: u64::MAX,
            previews_nodes: Vec::new(),
            previews_widths: Vec::new(),
            content: (u64::MAX, 0),
            previews_content: 0,
            first_images: FirstImages::default(),
            previews_all: std::env::var("PROJEKT_PREVIEWS").is_ok_and(|v| v == "all"),
            pinned: BTreeSet::new(),
            search_tree: String::new(),
            fixed: None,
            focus_after: None,
            transition: None,
            max_id_known: u64::MAX,
            browse: None,
            pending_drop: None,
            calibration,
            file_choice: None,
            lines_tree: Vec::new(),
            rect_up: None,
            rect_ableton: None,
            rect_source_audio: None,
            export_window: Default::default(),
            depth_window: Default::default(),
            hover: None,
            previews_animated: BTreeSet::new(),
            curves: ChannelHistory::default(),
            comments: CommentsState::default(),
            help: false,
            code_windows: CodeWindows::default(),
            subtitles: Default::default(),
            framing: Default::default(),
            mapping: Default::default(),
            toasts,
            mep,
            mep_saved: mep,
            catalog: Catalog::default(),
            source_transport: None,
            seek: None,
            menu_fil: None,
            examples: help::examples(8),
            recent,
            recent_existence: recent::Existence::default(),
            last_cursor: None,
            gesture: 0,
            settings: PreviewSettings { mode, clock: preview_modes::Clock::new(Instant::now()) },
            fps: 60.0,
            time_rendered_ms: 0.0,
            frame_times: Default::default(),
            limit_frame_rate,
            limit_surface: limit_frame_rate,
            last_evaluation: Instant::now(),
            dialog: None,
            confirmation: None,
            confirmation_error: None,
            quitting: false,
            changes_discarded: false,
            questions: 0,
            maj,
            language_preference,
            maj_confirmation: false,
            search_menu: Search::default(),
            search_tab: None,
            lasso: view::Lasso::default(),
            node_cache: view::NodeCache::default(),
            transform: TSTransform::IDENTITY,
            rect_editor: Rect::NOTHING,
            rect_work_y: None,
            channel_menu: None,
            outputs: BTreeMap::new(),
            screens: screens::detect(),
            component_dialog: None,
            projectors: Default::default(),
            renaming: None,
            expressions: Default::default(),
            frame_all: true,
            framing_auto: None,
            last_backup: Instant::now(),
            binding,
            binding_error,
            mcp,
            ports_occupied,
            remote: Remote::default(),
            loading_scene: None,
            session: DocumentSession::default(),
            scene_drafts,
            last_scene_backup: Instant::now(),
            scene_offers,
            session_offers,
            pending_audio_diagnostic: None,
            window_ableton: false,
            window_performance: false,
            cues: Default::default(),
            surfaces_panel: Default::default(),
            panels,
            performance,
            show_costs: true,
            ableton_edit: None,
            ableton_browse: None,
            channel_input: Default::default(),
            audio_devices: Vec::new(),
            silences: crate::audio_diagnostics::Silences::default(),
            devices_maj: None,
            gui_test: gui_test::Positions::from_env(),
            profile: gui_test::Profile::from_env(),
            ms_editor: 0.0,
        }
    }

    /// Main project: the user's, even when a scene is loaded.
    fn main(&self) -> &Project {
        self.main.as_ref().unwrap_or(&self.project)
    }

    fn main_mut(&mut self) -> &mut Project {
        match self.main.as_mut() {
            Some(p) => p,
            None => &mut self.project,
        }
    }

    /// True if the main project or the open document has unsaved changes.
    fn modified_open(&self) -> bool {
        self.project.modified() || self.main.as_ref().is_some_and(Project::modified)
    }

    /// Automatic save of the main project (the loaded scene saves into its
    /// file, with Ctrl+S).
    fn back_up_auto(&mut self) -> Result<(), String> {
        let config = &self.config;
        match self.main.as_mut() {
            Some(p) => p.write_autosave(config),
            None => self.project.write_autosave(config),
        }
    }

    /// Keeps the draft of the loaded scene in step with it: removed once there is nothing left to
    /// save, written at the pace of the autosave, or at once if `now`.
    fn back_up_scene(&mut self, now: bool) {
        let scene = self.main.is_some().then_some(&self.project);
        let main = self.main.as_ref().and_then(|p| p.path.as_deref());
        let write = now || self.last_scene_backup.elapsed() > AUTOSAVE;
        if write {
            self.last_scene_backup = Instant::now();
        }
        match self.scene_drafts.follow(scene, main, write) {
            Ok(Some(notice)) => self.notify(Level::Warning, notice),
            Ok(None) => {}
            Err(e) => self.report(e),
        }
    }

    /// Commits the typing in progress to the graph: code windows (docked or detached), node name,
    /// note or frame window (left open). Before every decision that depends on what is unsaved,
    /// never on every frame.
    fn commit_typing(&mut self) {
        self.send_code(true);
        if let Err(e) = sync::commit_name(&mut self.project.history, &mut self.renaming) {
            self.report(e);
        }
        if let Err(e) = self.comments.commit(&mut self.project.history) {
            self.report(e);
        }
        self.expressions.commit(&mut self.project.history);
        if let Some(e) = self.surfaces_panel.commit(&mut self.project.history) {
            self.report(e);
        }
    }

    /// The main window is asked to close (its button, Ctrl+Q): with unsaved changes it stays open
    /// and the question is asked. Never held back once the closing is decided (answer given,
    /// restart after an update).
    fn intercept_close(&mut self, ctx: &egui::Context) {
        if self.quitting || !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        self.commit_typing();
        if !self.modified_open() && !self.calibration.unsaved() {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        // The question is only drawn in a visible window.
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        // A question already on screen stays, with the action it is about.
        if self.confirmation.is_none() {
            self.ask_confirmation(Replacement::Close, None);
        }
    }

    /// Shows the unsaved changes question before `r`; `error`: why the save just failed.
    fn ask_confirmation(&mut self, r: Replacement, error: Option<String>) {
        self.confirmation = Some(r);
        self.questions += 1;
        self.confirmation_error = error;
    }

    /// Open documents with unsaved changes, as named in the question.
    fn unsaved_documents(&self) -> Vec<String> {
        use projekt_i18n::t;
        let name = |p: &Project| match p.path.as_deref().and_then(Path::file_name) {
            Some(n) => n.to_string_lossy().into_owned(),
            None => t!("dialog.unsaved.untitled"),
        };
        let mut names = vec![];
        if self.main().modified() {
            names.push(t!("dialog.unsaved.project", name = name(self.main())));
        }
        if self.main.is_some() && self.project.modified() {
            names.push(t!("dialog.unsaved.scene", name = name(&self.project)));
        }
        names
    }

    /// "Language" submenu: system language or one of the catalog, each written in its own.
    fn menu_language(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(projekt_i18n::t!("menu.help.language.title"), |ui| {
            theme::menu_padding(ui);
            let automatic = (Preference::Auto, projekt_i18n::t!("menu.help.language.auto"));
            let languages = projekt_i18n::LANGUAGES.iter().map(|l| (Preference::Language(l.code), l.native_name.to_string()));
            for (preference, name) in std::iter::once(automatic).chain(languages) {
                if theme::menu_radio(ui, self.language_preference == preference, &name).clicked() {
                    self.choose_language(preference);
                    ui.close();
                }
            }
        });
    }

    /// Saves the language preference and asks for a restart: the labels are computed at startup.
    fn choose_language(&mut self, preference: Preference) {
        if preference == self.language_preference {
            return;
        }
        match preference.save(self.config.folder()) {
            Ok(()) => {
                self.language_preference = preference;
                self.notify(Level::Warning, projekt_i18n::t!("toast.language.restart"));
            }
            Err(e) => {
                let text = projekt_i18n::t!("io.write", path = self.config.folder().display(), error = e);
                self.notify(Level::Error, text);
            }
        }
    }

    fn report(&mut self, text: impl Into<String>) {
        let text = text.into();
        let level = Level::guess(&text);
        self.notify(level, text);
    }

    /// Does the node produce a texture (hence a preview)? Value and channel nodes do not.
    fn produces_texture(&self, n: NodeId) -> bool {
        self.project
            .history
            .graph()
            .node(n)
            .is_some_and(|x| registry().get(&x.kind).is_some_and(|k| k.outputs.iter().any(|p| p.type_ == PortType::Texture)))
    }

    /// Preview mode chosen by the user (toolbar, MCP): remembered in the configuration.
    fn set_mode(&mut self, mode: PreviewMode) {
        if mode != self.settings.mode {
            self.settings.mode = mode;
            self.save_mode();
        }
    }

    /// Puts a project opened or saved at the front of the recent list, and stores the list.
    fn remember_recent(&mut self, path: &Path) {
        self.recent.push(path, &std::env::current_dir().unwrap_or_default());
        self.save_recent();
    }

    /// Removes one project from the recent list (the file is untouched).
    fn forget_recent(&mut self, path: &Path) {
        if self.recent.remove(path) {
            self.save_recent();
        }
    }

    fn save_recent(&mut self) {
        if let Err(e) = self.config.remember_recent(&self.recent) {
            self.report(e);
        }
    }

    fn save_mode(&mut self) {
        if let Err(e) = self.config.remember_mode_preview(self.settings.mode.name()) {
            self.report(e);
        }
    }

    /// Pauses the project animation (Space): project time is frozen, the output stays displayed.
    fn toggle_pause(&mut self) {
        self.settings.clock.toggle(Instant::now());
    }

    /// Editor node under the pointer, for the hover preview (node geometry, graph coordinates).
    fn node_hovered(&self, ctx: &egui::Context) -> Option<NodeId> {
        if self.tab != Tab::Editor {
            return None;
        }
        let p = ctx.pointer_latest_pos().filter(|p| self.rect_editor.contains(*p))?;
        let q = self.transform.inverse() * p;
        let size = vec2(sync::SIZE_NODE[0], sync::SIZE_NODE[1]);
        self.project
            .history
            .graph()
            .children(self.level())
            .filter(|n| Rect::from_min_size(pos2(n.position[0], n.position[1]), size).contains(q))
            .map(|n| n.id)
            .last()
    }

    /// Nodes with a visible preview: those of the editor in the displayed area, the selection
    /// (panel, viewer) and the preview source of the displayed components.
    fn nodes_a_preview(&self) -> Vec<NodeId> {
        let area = self.rect_editor;
        let view = (area.is_positive() && area.is_finite()).then(|| (self.transform.inverse() * area).expand(sync::SIZE_NODE[0]));
        choose_previews(self.project.history.graph(), self.level(), &self.selection, self.tab == Tab::Editor, view)
    }

    /// All output nodes of the project (components included), by id.
    fn nodes_output(&self) -> Vec<NodeId> {
        self.project.history.graph().nodes().filter(|n| n.kind == "output.screen").map(|n| n.id).collect()
    }

    /// The output nodes, in the order the mapping mode prefers them: the one already in the mode,
    /// then those whose window is open, then the others.
    fn outputs_by_priority(&self) -> Vec<NodeId> {
        let mut nodes = self.nodes_output();
        nodes.sort_by_key(|n| (!self.mapping.is_active(*n), !self.outputs.get(n).is_some_and(|f| f.open)));
        nodes
    }

    /// Component displayed in the editor (`None`: root).
    fn level(&self) -> Option<NodeId> {
        self.mirror.level()
    }

    /// Screen chosen for an output (`screen` parameter): `None` for the window's own.
    fn screen_of(&self, n: NodeId) -> Option<usize> {
        match self.project.history.graph().node(n).and_then(|x| x.params.get("screen")) {
            Some(ParamValue::Int(i)) if *i > 0 && (*i as usize) <= self.screens.len() => Some(*i as usize - 1),
            _ => None,
        }
    }

    /// Shows the component `level` (`None`: the root) and frames it.
    fn go_at_level(&mut self, level: Option<NodeId>) {
        let level = level.filter(|c| self.project.history.graph().is_component(*c));
        if level == self.level() {
            return;
        }
        self.send_code(true);
        // Zoom in when going down into a component, out when going up.
        let g = self.project.history.graph();
        let incoming = match (self.level(), level) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some(old), Some(new)) => g.ancestors(Some(new)).contains(&old),
        };
        self.transition = Some(incoming);
        self.mirror.set_level(level);
        self.selection.clear();
        self.selection_manual.clear();
        self.selection_editor.clear();
        self.renaming = None;
        self.frame_all = true;
    }

    /// Leaves the open component ("Up" button, Backspace, Escape): the component left
    /// stays selected.
    fn up(&mut self) {
        let Some((parent, c)) = target_up(self.project.history.graph(), self.level()) else { return };
        self.go_at_level(parent);
        self.selection_manual = vec![c];
        self.selection = vec![c];
    }

    /// Goes to node `n` (opens its level if needed), selects and frames it.
    fn go_at_node(&mut self, n: NodeId) {
        let Some((parent, change)) = target_go_at_node(self.project.history.graph(), self.level(), n) else { return };
        self.go_at_level(parent);
        self.selection_manual = vec![n];
        self.selection = vec![n];
        if change {
            self.focus_after = Some(n);
        } else {
            self.frame(true);
        }
    }

    /// Looks for a newly created node (id larger than all those already seen): it
    /// takes the focus of the parameters panel.
    fn focus_new_node(&mut self) {
        let g = self.project.history.graph();
        let max = g.nodes().map(|n| n.id.0).max().unwrap_or(0);
        let old = self.max_id_known;
        self.max_id_known = max;
        if old == u64::MAX || max <= old {
            return;
        }
        let level = self.level();
        if let Some(n) = g.nodes().filter(|n| n.id.0 > old && n.parent == level).map(|n| n.id).max() {
            self.selection_manual = vec![n];
        }
    }

    fn group_selection(&mut self) {
        let ids = self.nodes_selected();
        if ids.is_empty() {
            self.report(projekt_i18n::t!("toast.group.select_nodes"));
            return;
        }
        match apply(&mut self.project.history, Command::Group { nodes: ids, name: None }, None) {
            Ok(c) => {
                self.selection_manual = c.into_iter().collect();
                self.selection = self.selection_manual.clone();
            }
            Err(e) => self.report(e),
        }
    }

    /// Arranges the selected nodes (or the whole displayed level) from left to right following the
    /// flow. A single batch of moves: a single undo step.
    fn arrange(&mut self) {
        let level = self.level();
        let selection = self.nodes_selected();
        let cmd = if selection.is_empty() {
            arrange::arrange(self.project.history.graph(), level, None)
        } else {
            arrange::arrange(self.project.history.graph(), level, Some(&selection))
        };
        if let Err(e) = apply(&mut self.project.history, cmd, None) {
            self.report(e);
        }
    }

    /// Ungroups the selected components (a single undo step).
    fn ungroup(&mut self) {
        let g = self.project.history.graph();
        let components: Vec<NodeId> = self.nodes_selected().into_iter().filter(|n| g.is_component(*n)).collect();
        if components.is_empty() {
            self.report(projekt_i18n::t!("toast.ungroup.select_component"));
            return;
        }
        let cmd = Command::Batch(components.iter().map(|c| Command::Ungroup { component: *c }).collect());
        match apply(&mut self.project.history, cmd, None) {
            Ok(_) => {
                self.selection.clear();
                self.selection_manual.clear();
            }
            Err(e) => self.report(e),
        }
    }

    /// Imports a component file at the center of the editor, into the displayed component.
    fn import_path(&mut self, path: &std::path::Path) {
        let file = match library::read(path) {
            Ok(f) => f,
            Err(e) => return self.report(e),
        };
        let c = self.transform.inverse() * self.rect_editor.center();
        let pos = if c.x.is_finite() && c.y.is_finite() { [c.x, c.y] } else { [0.0, 0.0] };
        let r = file
            .import_command(self.project.history.graph(), pos, self.level())
            .map_err(|e| e.to_string())
            .and_then(|(cmd, id)| apply(&mut self.project.history, cmd, None).map(|_| id));
        match r {
            Ok(id) => {
                self.selection_manual = vec![id];
                self.selection = vec![id];
                self.report(projekt_i18n::t!("toast.component.imported", name = file.name()));
            }
            Err(e) => self.report(e),
        }
    }

    /// Switches project: the main project and the loaded scene are replaced.
    fn replace_project(&mut self, project: Project) {
        self.close_code_windows();
        self.main = None;
        self.project = project;
        self.reset_document();
        self.project_replaced();
    }

    /// The main project was just replaced: what was asked for the previous one (scene being read,
    /// file explorer, scene table being edited) and the loaded scene are no longer about it.
    fn project_replaced(&mut self) {
        self.session.replace_project();
        self.calibration.project_replaced();
        self.ableton_edit = None;
        self.remote.unload();
        let _ = self.back_up_auto();
        self.back_up_scene(false);
        self.scene_offers = self.scene_drafts.find(self.project.path.as_deref(), None);
    }

    /// Closes the code windows, committing their pending typing to the current document first:
    /// call it before the document is replaced.
    fn close_code_windows(&mut self) {
        for e in self.code_windows.clear(&mut self.project.history, Instant::now()) {
            self.report(e);
        }
    }

    /// New engine (clean states) and editor rebuilt for the current document.
    fn reset_document(&mut self) {
        self.engine = self.engine.fresh_for_project(self.project.path.as_deref().and_then(Path::parent));
        self.reset_editor();
    }

    /// Editor rebuilt for the current document, whose engine is already new.
    fn reset_editor(&mut self) {
        self.cues.reset();
        self.calibration.facade.document_replaced();
        self.panels.reset();
        self.performance.reset();
        self.previews.clear(&self.rs);
        // Another document: its revisions, node ids and pins have nothing to do with the last one's.
        self.content = (u64::MAX, 0);
        self.previews_revision = u64::MAX;
        self.first_images = FirstImages::default();
        self.pinned.clear();
        self.mirror.reset();
        self.node_cache = view::NodeCache::default();
        // The windows were closed (and committed) before the replacement, see `close_code_windows`.
        self.code_windows.forget();
        self.framing = Default::default();
        self.selection.clear();
        self.selection_manual.clear();
        self.selection_editor.clear();
        self.fixed = None;
        self.focus_after = None;
        self.max_id_known = u64::MAX;
        self.curves = ChannelHistory::default();
        self.comments = CommentsState::default();
        // Typed path windows and name field: about the previous document (opening is about none).
        self.dialog.take_if(|d| !d.open);
        self.component_dialog = None;
        self.renaming = None;
        self.expressions = Default::default();
    }

    /// Performs the project replacement.
    fn replace(&mut self, r: Replacement) {
        match r {
            Replacement::New => self.replace_project(Project::empty()),
            Replacement::Open(path) => match Project::open(&path) {
                Ok(p) => {
                    self.replace_project(p);
                    self.remember_recent(&path);
                    crate::journal::project_opened(Some(&path));
                    self.report(projekt_i18n::t!("toast.project.opened", path = path.display()));
                }
                Err(e) => self.report(e),
            },
            // The window closes at the end of the frame, see `ui`.
            Replacement::Close => self.quitting = true,
        }
    }

    /// Commits the pending typing, then replaces the project, or asks for confirmation if it has
    /// unsaved changes (autosave is then left untouched).
    fn request_replacement(&mut self, r: Replacement) {
        self.commit_typing();
        if self.modified_open() || self.calibration.unsaved() {
            self.ask_confirmation(r, None);
        } else {
            self.replace(r);
        }
    }

    /// Receives the Master commands, runs them, announces the state and provides the engine's
    /// Ableton snapshot (every frame).
    fn sync_ableton(&mut self) {
        let controls = self.binding.as_ref().map(LinkHandle::drain_controls).unwrap_or_default();
        // A scene replaces the document: what was typed a moment ago counts as unsaved.
        if controls.iter().any(|c| matches!(c, Control::Scene(n) if *n != 0)) {
            self.commit_typing();
        }
        let effects: Vec<Effect> = {
            // Scene table and folder: those of the main project, even during a scene.
            let modified = self.modified_open();
            let main = self.main.as_ref().unwrap_or(&self.project);
            let folder = main.path.as_deref().and_then(Path::parent);
            let table = main.history.graph().ableton();
            controls.into_iter().filter_map(|c| self.remote.process(c, table, folder, modified)).collect()
        };
        for e in effects {
            self.run_effect(e);
        }
        match &self.binding {
            Some(l) => {
                self.engine.set_ableton(Some(l.snapshot()));
                l.set_status(self.remote.status());
            }
            // Without a binding, the state stays "absent": it is only signaled on the first frame where it
            // disappears. Otherwise every frame would mark the state as changed and all the time-based nodes
            // would be recomputed, even when paused.
            None if self.engine.ableton().is_some() => self.engine.set_ableton(None),
            None => {}
        }
    }

    /// Runs an effect of a Master command or of the Ableton window.
    fn run_effect(&mut self, e: Effect) {
        match e {
            Effect::Fullscreen(on) => {
                let nodes = self.nodes_output();
                if nodes.is_empty() {
                    self.remote.report(projekt_i18n::t!("toast.output.fullscreen_no_output"));
                    return;
                }
                for n in nodes {
                    let f = if on { WindowOutput { open: true, fullscreen: true } } else { WindowOutput::default() };
                    self.outputs.insert(n, f);
                }
            }
            Effect::Scene { number, path } => {
                // Reading happens in the background: rendering continues meanwhile.
                let rx = master::read_scene(path.clone());
                self.loading_scene = Some(SceneRequest::new(number, path, self.session, rx));
            }
        }
    }

    /// Handles the pending MCP server requests, on this thread, before the frame evaluation:
    /// they go through `History` like a user gesture. Code typed but not yet sent (typing
    /// delay) is sent first, without forcing the send on every frame: the tools that save or
    /// replace the project force it themselves (see `McpHost`).
    /// `time`: instant of the current frame, the same as the frame evaluation's.
    fn process_mcp(&mut self, time: f32) -> usize {
        if self.mcp.is_none() {
            return 0;
        }
        self.send_code(false);
        let Some(mcp) = self.mcp.as_ref() else { return 0 };
        let mode_before = self.settings.mode;
        let replaces = {
            let mut host = McpHost {
                project: &mut self.project,
                main: &mut self.main,
                engine: Some(&mut self.engine),
                component: self.mirror.level(),
                time,
                project_replaces: false,
                settings: Some(&mut self.settings),
                code_windows: Some(&mut self.code_windows),
                renaming: Some(&mut self.renaming),
                comments: Some(&mut self.comments),
                frame_times: Some(&self.frame_times),
                cues: Some(&mut self.cues),
            };
            let n = mcp.bridge.process(&mut host);
            (host.project_replaces, n)
        };
        if self.settings.mode != mode_before {
            self.save_mode();
        }
        // A project opened by an agent replaces the document: same reset as "Open", except the
        // engine, which `McpHost::open` has already replaced.
        if replaces.0 {
            self.reset_editor();
            self.project_replaced();
        }
        // Also while the window is hidden: the draft of a scene just saved goes away.
        if replaces.1 > 0 {
            self.back_up_scene(false);
        }
        replaces.1
    }

    /// Applies the scene read in the background, as soon as it is ready.
    fn receive_scene(&mut self) {
        let Some(request) = self.loading_scene.take() else { return };
        let number = request.number;
        match request.poll(self.session) {
            SceneArrival::Ready(graph) => self.apply_scene(number, request.path, graph),
            SceneArrival::Failed(e) => self.remote.report(projekt_i18n::t!("toast.scene.error", number = number, e = e)),
            SceneArrival::Waiting => self.loading_scene = Some(request),
            SceneArrival::Interrupted => self.remote.report(projekt_i18n::t!("toast.scene.interrupted", number = number)),
            SceneArrival::Stale => {}
        }
    }

    /// The scene replaces the displayed graph; the main project is set aside (see
    /// [`put_scene`]) and keeps its scene table, its slot names and its autosave.
    fn apply_scene(&mut self, number: u8, path: PathBuf, graph: Graph) {
        // A project modified during the read, typing included, is not replaced.
        self.commit_typing();
        if self.modified_open() {
            self.remote.report(projekt_i18n::t!("toast.scene.refused_modified", number = number));
            return;
        }
        let offers = self.scene_drafts.find(None, Some(&path));
        self.display_scene(Some(number), Project::from_graph(graph, Some(path)));
        self.scene_offers = offers;
    }

    /// Puts `scene` in the editor; `number`: its place in the scene table, if it has one.
    fn display_scene(&mut self, number: Option<u8>, scene: Project) {
        let name = scene.path.as_deref().and_then(Path::file_stem).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        self.close_code_windows();
        put_scene(&mut self.project, &mut self.main, scene);
        self.session.replace_document();
        self.reset_document();
        let _ = self.back_up_auto();
        match number {
            Some(n) => self.remote.load(n, &name),
            None => self.remote.unload(),
        }
        self.frame_all = true;
    }

    /// Number of the scene file `path` in the scene table of the main project.
    fn scene_number(&self, path: &Path) -> Option<u8> {
        let folder = self.scene_folder()?;
        let scenes = &self.main().history.graph().ableton().scenes;
        let i = scenes.iter().position(|s| !s.trim().is_empty() && same_target(&folder.join(s), path))?;
        u8::try_from(i + 1).ok()
    }

    /// Puts the first offered draft back in the editor, as unsaved changes of its scene. Refused if
    /// the scene on screen has unsaved changes: it would be lost (the main project is set aside).
    fn recover_scene(&mut self) {
        self.commit_typing();
        if self.main.is_some() && self.project.modified() {
            self.notify(Level::Warning, projekt_i18n::t!("dialog.scene_draft.save_first"));
            return;
        }
        if self.scene_offers.is_empty() {
            return;
        }
        // The other drafts stay on disk: offered again when their project or their scene opens.
        let draft = std::mem::take(&mut self.scene_offers).swap_remove(0);
        self.display_scene(self.scene_number(&draft.scene), draft.project());
        // The scene that was on screen had nothing left to save.
        self.scene_drafts.abandon();
        self.scene_drafts.adopt(&draft);
    }

    /// Opens the first offered session copy as a modified project. Refused if an open document has
    /// unsaved changes: they would be lost. The copy goes only once its work is in the automatic
    /// copy of this instance.
    fn recover_session(&mut self) {
        self.commit_typing();
        if self.modified_open() {
            self.notify(Level::Warning, projekt_i18n::t!("dialog.session_copy.save_first"));
            return;
        }
        if self.session_offers.is_empty() {
            return;
        }
        // The other copies stay on disk: offered again at the next start.
        let copy = std::mem::take(&mut self.session_offers).swap_remove(0);
        self.replace_project(copy.project());
        crate::journal::project_opened(copy.path.as_deref());
        match self.back_up_auto() {
            Ok(()) => self.config.settle_session_copy(&copy),
            Err(e) => self.report(e),
        }
    }

    /// Question about the work left by a run that ended before saving it: a whole session first
    /// (recovering it replaces the project), then the scenes of the project.
    fn window_drafts(&mut self, ctx: &egui::Context) {
        use projekt_i18n::t;
        // One question at a time, and none over a set being played.
        if self.confirmation.is_some() || self.performance.active {
            return;
        }
        if let Some(copy) = self.session_offers.first() {
            let message = match &copy.path {
                Some(path) => t!("dialog.session_copy.message", path = path.display()),
                None => t!("dialog.session_copy.message_untitled"),
            };
            match draft_question(ctx, "session-copy", t!("dialog.session_copy.title"), message, t!("dialog.session_copy.later_tooltip")) {
                Some(DraftAnswer::Recover) => self.recover_session(),
                Some(DraftAnswer::Discard) => {
                    let copy = self.session_offers.remove(0);
                    self.config.settle_session_copy(&copy);
                }
                Some(DraftAnswer::Later) => self.session_offers.clear(),
                None => {}
            }
        } else if let Some(draft) = self.scene_offers.first() {
            let message = t!("dialog.scene_draft.message", path = draft.scene.display());
            match draft_question(ctx, "scene-draft", t!("dialog.scene_draft.title"), message, t!("dialog.scene_draft.later_tooltip")) {
                Some(DraftAnswer::Recover) => self.recover_scene(),
                Some(DraftAnswer::Discard) => {
                    let draft = self.scene_offers.remove(0);
                    self.scene_drafts.discard(&draft);
                }
                Some(DraftAnswer::Later) => self.scene_offers.clear(),
                None => {}
            }
        }
    }

    /// Ableton state in the tool bar, after the transport source: a dot and one or two words, the
    /// full state in the tooltip. A click opens the slots and scenes window. It is the only place
    /// of this state in the editor (the status bar does not repeat it).
    fn indicator_ableton(&mut self, ui: &mut egui::Ui) {
        let (full, color, hover) = self.ableton_state();
        let short = self.ableton_short();
        let tooltip = if hover.is_empty() { full } else { format!("{full}\n{hover}") };
        let response = theme::bar_status(ui, color, short, self.window_ableton, &tooltip);
        self.rect_ableton = self.gui_test.is_some().then_some(response.rect);
        if response.clicked() {
            self.window_ableton = !self.window_ableton;
        }
    }

    /// Whether the Ableton reception is off because the Projekt Link port is taken.
    fn link_port_busy(&self) -> bool {
        self.binding.is_none() && self.ports_occupied.contains(&"Link")
    }

    /// One or two words for the Ableton state (tool bar).
    fn ableton_short(&self) -> String {
        use projekt_i18n::t;
        match (&self.binding, self.engine.ableton()) {
            (None, _) if self.link_port_busy() => t!("toolbar.ableton.port_busy"),
            (None, _) => t!("toolbar.ableton.unavailable"),
            (Some(_), Some(snap)) => {
                let r = master::summarize(snap, self.main().history.graph().ableton());
                match (r.connected, r.bpm) {
                    (false, _) => t!("toolbar.ableton.waiting"),
                    (true, Some(bpm)) => t!("toolbar.ableton.tempo", bpm = format!("{bpm:.0}")),
                    (true, None) => t!("toolbar.ableton.connected"),
                }
            }
            (Some(_), None) => t!("toolbar.ableton.waiting"),
        }
    }

    /// State of Projekt Link (Ableton): text, colour and tooltip, shared by the tool bar and the
    /// performance view so that one state has one colour (charter: `OK`, `ERROR`, `TEXT_SOFT`).
    fn ableton_state(&self) -> (String, Color32, String) {
        use projekt_i18n::t;
        match (&self.binding, self.engine.ableton()) {
            (None, _) => {
                let mut text = t!("ableton.status.unavailable");
                if self.link_port_busy() {
                    text = format!("{text} ({})", t!("toolbar.ableton.port_busy"));
                }
                (text, theme::ERROR, self.binding_error.clone().unwrap_or_default())
            }
            (Some(_), Some(snap)) => {
                let r = master::summarize(snap, self.main().history.graph().ableton());
                let color = if r.connected { theme::OK } else { theme::TEXT_SOFT };
                (master::summary_text(&r), color, t!("ableton.status.click_tooltip"))
            }
            (Some(_), None) => (t!("ableton.status.waiting_link"), theme::TEXT_SOFT, String::new()),
        }
    }

    /// Draws the performance view in the central area and applies what it asks.
    fn show_performance(&mut self, ui: &mut egui::Ui) {
        let outputs: Vec<(NodeId, String)> = {
            let g = self.project.history.graph();
            self.nodes_output().into_iter().map(|n| (n, g.path(n).unwrap_or_default())).collect()
        };
        let gpu_ms = if self.engine.gpu_timing_available() { self.engine.gpu_frame().map(|d| d.as_secs_f32() * 1000.0) } else { None };
        let (text, color, _) = self.ableton_state();
        let info = crate::performance_view::Indicators { fps: self.fps, gpu_ms, ableton: (text, color) };
        let previews = &self.previews;
        let texture = |n: NodeId| previews.id(n);
        let mut env = crate::performance_view::Env {
            history: &mut self.project.history,
            engine: &self.engine,
            cues: &mut self.cues,
            panels: &mut self.panels,
            learn: &mut self.midi_learn,
            gesture: self.gesture,
            black: &mut self.remote.black,
            outputs: &outputs,
            texture: &texture,
            info: &info,
        };
        let outcome = self.performance.show(ui, &mut env);
        for e in outcome.errors {
            self.report(e);
        }
        if outcome.create_game_panel {
            self.run(ui.ctx(), Act::CreateGamePanel);
        }
        if outcome.leave {
            self.performance.toggle(&mut self.panels);
        }
    }

    /// Writes the state of the performance view to the preferences when it changed.
    fn remember_performance(&mut self) {
        if let Some(state) = self.performance.changed(&self.panels)
            && let Err(e) = self.config.remember_performance_view(&state)
        {
            self.report(e);
        }
    }

    /// "Performance" window: GPU time per frame, output frame rate, nodes by cost.
    fn show_window_performance(&mut self, ctx: &egui::Context) {
        if !self.window_performance {
            return;
        }
        let mut open = true;
        let mut target = None;
        let shown = theme::Floating::new("performance", projekt_i18n::t!("window.performance.title"))
            .place(theme::Place::Right)
            .resizable(theme::WINDOW_WIDTH)
            .show(ctx, |ui| {
                target = crate::performance::panel(ui, self.project.history.graph(), &self.engine, self.fps, &self.frame_times);
            });
        open &= !shown.closed;
        self.window_performance = open;
        if let Some(n) = target {
            self.selection = std::iter::once(n).collect();
        }
    }

    /// "Ableton" window: slot names and scene table, saved in the project.
    fn show_window_ableton(&mut self, ctx: &egui::Context) {
        if !self.window_ableton {
            return;
        }
        let mut edit = self.ableton_edit.take().unwrap_or_else(|| self.main().history.graph().ableton().clone());
        edit.scenes.resize(Ableton::SCENES_MAX, String::new());
        let mut open = true;
        let (mut validate, mut reset, mut load, mut browse) = (false, false, None, None);
        let browsing = self.ableton_browse.is_some();
        let shown = theme::Floating::new("ableton", "Ableton").place(theme::Place::Right).width(theme::WINDOW_WIDTH_WIDE).show(ctx, |ui| {
            // One form for slots and scenes: a shared label column, then the fields filling the
            // width (the scene buttons at the right end). It scrolls above the fixed actions.
            let slot_labels: Vec<String> = (1..=SLOTS as u8).map(|s| projekt_i18n::t!("ableton.window.slot_n", s = s)).collect();
            let scene_labels: Vec<String> = (1..=edit.scenes.len()).map(|n| projekt_i18n::t!("ableton.window.scene_n", n = n as i32)).collect();
            let label_w = theme::label_column_width(ui, slot_labels.iter().chain(&scene_labels).map(String::as_str));
            let body = ui.available_height() - theme::window_actions_height(ui);
            egui::ScrollArea::vertical().max_height(body).auto_shrink([false, true]).show(ui, |ui| {
                ui.set_width(ui.available_width() - theme::SCROLL_GUTTER);
                theme::window_section(ui, &projekt_i18n::t!("ableton.window.slot_names"), true);
                for (s, label) in (1..=SLOTS as u8).zip(&slot_labels) {
                    ui.horizontal(|ui| {
                        theme::form_label(ui, label, label_w);
                        let mut name = edit.slot_names.get(&s).cloned().unwrap_or_default();
                        if ui.add(egui::TextEdit::singleline(&mut name).margin(theme::FIELD_MARGIN).desired_width(f32::INFINITY)).changed() {
                            if name.trim().is_empty() {
                                edit.slot_names.remove(&s);
                            } else {
                                edit.slot_names.insert(s, name);
                            }
                        }
                    });
                }
                theme::window_section(ui, &projekt_i18n::t!("ableton.window.scenes"), false);
                for (i, (path, label)) in edit.scenes.iter_mut().zip(&scene_labels).enumerate() {
                    let n = i as i32 + 1;
                    ui.horizontal(|ui| {
                        theme::form_label(ui, label, label_w);
                        theme::row_from_right(ui, |ui| {
                            if ui.add_enabled(!path.trim().is_empty(), egui::Button::new(projekt_i18n::t!("ableton.window.load"))).clicked() {
                                load = Some(n);
                            }
                            if ui.add_enabled(!browsing, egui::Button::new(projekt_i18n::t!("param.path.browse"))).clicked() {
                                browse = Some(i);
                            }
                            ui.add(egui::TextEdit::singleline(path).margin(theme::FIELD_MARGIN).desired_width(ui.available_width()).hint_text(projekt_i18n::t!("ableton.window.scene_hint")));
                        });
                    });
                }
            });
            theme::window_actions(ui, |ui| {
                validate |= theme::button_primary(ui, true, &projekt_i18n::t!("ableton.window.apply")).clicked();
                reset |= ui.button(projekt_i18n::t!("ableton.window.reset")).clicked();
                // On the row of the buttons: one line, cut with an ellipsis rather than wrapped (a second
                // line would overflow the row height).
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(projekt_i18n::t!("ableton.window.undoable")).size(theme::TEXT_SMALL).color(theme::TEXT_SOFT)).truncate());
                });
            });
        });
        open &= !shown.closed;
        if reset {
            edit = self.main().history.graph().ableton().clone();
        }
        if validate {
            let mut settings: Ableton = edit.clone();
            while settings.scenes.last().is_some_and(|s| s.trim().is_empty()) {
                settings.scenes.pop();
            }
            match apply(&mut self.main_mut().history, Command::SetAbleton { ableton: settings }, None) {
                Ok(_) => self.report(projekt_i18n::t!("ableton.window.saved_in_project")),
                Err(e) => self.report(e),
            }
            edit = self.main().history.graph().ableton().clone();
        }
        self.ableton_edit = Some(edit);
        if !open {
            self.window_ableton = false;
            self.ableton_edit = None;
        }
        if let Some(i) = browse {
            self.ask_scene(i);
        }
        if let Some(n) = load {
            // Same path as the Master command (scene refused if the project is modified).
            self.commit_typing();
            let modified = self.modified_open();
            let folder = self.main().path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
            let table = self.main().history.graph().ableton().clone();
            if let Some(e) = self.remote.process(Control::Scene(n), &table, folder.as_deref(), modified) {
                self.run_effect(e);
            }
        }
    }

    /// Unsaved changes question, before New, Open or the closing of the window.
    fn window_confirmation(&mut self, ctx: &egui::Context) {
        use projekt_i18n::t;
        let Some(pending) = &self.confirmation else { return };
        let message = match pending {
            Replacement::Close => t!("dialog.unsaved.close_message"),
            Replacement::New | Replacement::Open(_) => t!("dialog.unsaved.message"),
        };
        let documents = self.unsaved_documents();
        // A calibration measurement in no file: told here, "Save" does not write it.
        let measurement = self.calibration.unsaved();
        let only_measurement = measurement && documents.is_empty();
        let closing = matches!(pending, Replacement::Close);
        let message = if only_measurement { t!("calibration.close.message") } else { message };
        let (mut answer, mut show_measurement) = (None, false);
        let shown = theme::Floating::dialog(("unsaved", self.questions), t!("dialog.unsaved.title")).show(ctx, |ui| {
            ui.add(egui::Label::new(message).wrap());
            for name in &documents {
                ui.add(egui::Label::new(RichText::new(name).strong()).wrap());
            }
            if let Some(e) = &self.confirmation_error {
                ui.add(egui::Label::new(RichText::new(e).color(theme::ERROR_TEXT)).wrap());
            }
            if measurement {
                if !only_measurement {
                    ui.add(egui::Label::new(RichText::new(t!("calibration.close.line")).strong()).wrap());
                }
                let fate = if closing { t!("calibration.close.lost") } else { t!("calibration.close.kept") };
                ui.add(egui::Label::new(RichText::new(fate).color(theme::WARNING)).wrap());
            }
            theme::window_actions(ui, |ui| {
                if only_measurement {
                    show_measurement = theme::button_primary(ui, true, &t!("calibration.close.show")).clicked();
                    let go_on = if closing { t!("calibration.close.discard") } else { t!("calibration.close.go_on") };
                    if ui.button(go_on).clicked() {
                        answer = Some(Answer::Discard);
                    }
                    if show_measurement || ui.button(t!("dialog.cancel")).clicked() {
                        answer = Some(Answer::Cancel);
                    }
                    return;
                }
                if theme::button_primary(ui, true, &t!("dialog.unsaved.save")).clicked() {
                    answer = Some(Answer::Save);
                }
                if ui.button(t!("dialog.unsaved.discard")).clicked() {
                    answer = Some(Answer::Discard);
                }
                if ui.button(t!("dialog.cancel")).clicked() {
                    answer = Some(Answer::Cancel);
                }
            });
        });
        if show_measurement {
            self.calibration.show_unsaved();
        }
        if let Some(a) = answer.or(shown.closed.then_some(Answer::Cancel)) {
            self.answer_confirmation(a);
        }
    }

    fn answer_confirmation(&mut self, answer: Answer) {
        let Some(r) = self.confirmation.take() else { return };
        self.confirmation_error = None;
        match answer {
            // No file yet: "Save as", then the pending action resumes if the save succeeds.
            Answer::Save if self.project.path.is_none() => self.ask_save_project(Some(r)),
            Answer::Save => {
                // An agent, or a code window, may have written since the question was asked.
                self.commit_typing();
                match self.save_open_documents() {
                    Ok(()) => self.replace(r),
                    Err(e) => self.ask_confirmation(r, Some(e)),
                }
            }
            Answer::Discard => {
                self.changes_discarded = matches!(r, Replacement::Close) && self.modified_open();
                self.replace(r);
            }
            Answer::Cancel => {}
        }
    }

    /// Saves the main project and the scene, each into its own file, if they are modified.
    fn save_open_documents(&mut self) -> Result<(), String> {
        for path in save_modified(&mut self.project, &mut self.main)? {
            self.remember_recent(&path);
            self.report(projekt_i18n::t!("toast.project.saved", path = path.display()));
        }
        Ok(())
    }

    // ----------------------------------------------------------- updates

    /// Help, "Check for updates".
    fn search_update(&mut self) {
        if self.maj.available.is_some() {
            self.maj.banner = true;
        } else {
            self.maj.verify(true);
            self.notify(Level::Info, projekt_i18n::t!("update.toast.checking"));
        }
    }

    /// Collects the results of the check and install threads (every frame).
    fn probe_update(&mut self, ctx: &egui::Context) {
        for e in self.maj.probe() {
            use crate::update::Event;
            match e {
                Event::Available(_) => {}
                Event::UpToDate => self.notify(Level::Success, projekt_i18n::t!("update.toast.up_to_date", version = crate::version())),
                Event::Error(e) => self.notify(Level::Warning, projekt_i18n::t!("update.toast.check_failed", e = e)),
                Event::InstallFailed(e) => self.notify(Level::Error, projekt_i18n::t!("update.toast.failed", e = e)),
                Event::InstallSucceeded => self.restart_after_install(ctx),
            }
        }
    }

    /// New version in place: closes the window, then `launch` starts the new version
    /// with the same project. A modified but unsaved project comes back through autosave
    /// (with no path passed as argument, the session is reloaded).
    fn restart_after_install(&mut self, ctx: &egui::Context) {
        let Some(folder) = self.maj.folder_app().map(Path::to_path_buf) else { return };
        let exe = folder.join(crate::update::install::name_executable());
        // Typing done during the install is an unsaved change too.
        self.commit_typing();
        let project = if self.modified_open() { None } else { self.main().path.clone() };
        crate::update::request_restart(crate::update::restart_program(&folder, &exe), project);
        // Already answered before the install: the closing asks nothing. A scene left unsaved comes
        // back through its draft.
        self.quitting = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// "Install and restart": offers to save first if the project is modified.
    fn request_install(&mut self) {
        self.commit_typing();
        if self.modified_open() || self.calibration.unsaved() {
            self.maj_confirmation = true;
            self.questions += 1;
        } else {
            self.launch_install();
        }
    }

    fn launch_install(&mut self) {
        if let Err(e) = self.maj.install() {
            self.notify(Level::Error, projekt_i18n::t!("update.toast.failed", e = e));
        }
    }

    /// Discreet banner under the menu: available version, or install progress.
    fn banner_update(&mut self, ui: &mut egui::Ui) {
        let (mut notes, mut install, mut page, mut later, mut ignore) = (false, false, false, false, false);
        let version = self.maj.available.as_ref().map(|m| m.version.clone()).unwrap_or_default();
        let can_install = self.maj.install_possible();
        ui.horizontal(|ui| {
            theme::bar_spacing(ui);
            if let Some(p) = self.maj.progress() {
                ui.spinner();
                ui.label(projekt_i18n::t!("update.toast.progress", version = version, step = p.step().label()));
                if p.step() == crate::update::Step::Download {
                    ui.add(egui::ProgressBar::new(p.fraction()).desired_width(theme::BANNER_PROGRESS_WIDTH).show_percentage());
                    let size = format!("{:.1}", p.bytes_received() as f64 / 1_048_576.0);
                    ui.label(RichText::new(projekt_i18n::t!("update.banner.megabytes", size = size)).small().color(theme::TEXT_SOFT));
                }
                return;
            }
            ui.label(RichText::new(projekt_i18n::t!("update.banner.available", version = version)).color(theme::ACCENT).strong());
            notes = ui.button(projekt_i18n::t!("update.banner.notes")).on_hover_text(projekt_i18n::t!("update.banner.whats_new")).clicked();
            if can_install {
                install = ui.button(projekt_i18n::t!("update.banner.install")).on_hover_text(projekt_i18n::t!("update.banner.install_tooltip")).clicked();
            } else {
                page = ui.button(projekt_i18n::t!("update.banner.download_page")).on_hover_text(projekt_i18n::t!("update.banner.download_page_tooltip")).clicked();
            }
            later = ui.button(projekt_i18n::t!("update.banner.later")).clicked();
            ignore = ui.button(projekt_i18n::t!("update.banner.ignore")).on_hover_text(projekt_i18n::t!("update.banner.ignore_tooltip")).clicked();
        });
        if notes {
            self.maj.notes_open = !self.maj.notes_open;
        }
        if install {
            self.request_install();
        }
        if page && let Err(e) = crate::update::open_page(&self.maj.page()) {
            self.report(e);
        }
        if later {
            self.maj.later();
        }
        if ignore && let Err(e) = self.maj.ignore() {
            self.report(e);
        }
    }

    /// Release notes window (simple markdown: headings, lists, text).
    fn window_update_notes(&mut self, ctx: &egui::Context) {
        if !self.maj.notes_open {
            return;
        }
        let Some(m) = self.maj.available.clone() else {
            self.maj.notes_open = false;
            return;
        };
        let shown = theme::Floating::new("update-notes", projekt_i18n::t!("update.notes.title", version = m.version)).show(ctx, |ui| {
            if !m.date.is_empty() {
                ui.label(RichText::new(&m.date).color(theme::TEXT_SOFT));
            }
            egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                ui.set_width(ui.available_width() - theme::SCROLL_GUTTER);
                let notes = m.notes_in(projekt_i18n::language());
                if notes.trim().is_empty() {
                    ui.label(projekt_i18n::t!("update.notes.empty"));
                }
                for line in notes.lines() {
                    let t = line.trim_end();
                    if let Some(title) = t.trim_start().strip_prefix('#') {
                        theme::window_section(ui, title.trim_start_matches('#').trim(), false);
                    } else if let Some(item) = t.trim_start().strip_prefix("- ").or_else(|| t.trim_start().strip_prefix("* ")) {
                        ui.add(egui::Label::new(format!("•  {item}")).wrap());
                    } else if t.is_empty() {
                        ui.add_space(theme::SPACE_XS);
                    } else {
                        ui.add(egui::Label::new(t).wrap());
                    }
                }
            });
        });
        self.maj.notes_open = !shown.closed;
    }

    /// Project modified at install time: save first?
    fn window_update_confirmation(&mut self, ctx: &egui::Context) {
        if !self.maj_confirmation {
            return;
        }
        let (mut save, mut without, mut undo) = (false, false, false);
        let (modified, measurement) = (self.modified_open(), self.calibration.unsaved());
        let shown = theme::Floating::dialog(("update-unsaved", self.questions), projekt_i18n::t!("dialog.unsaved.title")).show(ctx, |ui| {
            if modified {
                ui.add(egui::Label::new(projekt_i18n::t!("dialog.update_unsaved.message")).wrap());
            }
            if measurement {
                ui.add(egui::Label::new(projekt_i18n::t!("calibration.close.message")).wrap());
                ui.add(egui::Label::new(RichText::new(projekt_i18n::t!("calibration.close.lost")).color(theme::WARNING)).wrap());
            }
            theme::window_actions(ui, |ui| {
                if !modified {
                    without = ui.button(projekt_i18n::t!("calibration.close.discard_install")).clicked();
                    undo = ui.button(projekt_i18n::t!("dialog.cancel")).clicked();
                    return;
                }
                save = theme::button_primary(ui, true, &projekt_i18n::t!("dialog.update_unsaved.save_install")).clicked();
                without = ui.button(projekt_i18n::t!("dialog.update_unsaved.install_only")).on_hover_text(projekt_i18n::t!("dialog.update_unsaved.install_only_tooltip")).clicked();
                undo = ui.button(projekt_i18n::t!("dialog.cancel")).clicked();
            });
        });
        undo |= shown.closed;
        if save {
            match self.project.path.clone() {
                Some(_) => {
                    self.commit_typing();
                    match self.save_open_documents() {
                        Ok(()) => {
                            self.maj_confirmation = false;
                            self.launch_install();
                        }
                        Err(e) => self.report(e),
                    }
                }
                None => {
                    self.maj_confirmation = false;
                    self.notify(Level::Warning, projekt_i18n::t!("toast.update.needs_file"));
                }
            }
        } else if without {
            self.maj_confirmation = false;
            self.launch_install();
        } else if undo {
            self.maj_confirmation = false;
        }
    }

    // ---------------------------------------------------------------- actions

    fn run(&mut self, ctx: &egui::Context, act: Act) {
        // The performance view's padlock: nothing that changes the graph (or replaces the project) runs.
        if self.performance.active && act.changes_structure() {
            self.notify(Level::Warning, projekt_i18n::t!("perfview.locked.message"));
            return;
        }
        match act {
            Act::New => self.request_replacement(Replacement::New),
            Act::OpenRecent(path) => self.request_replacement(Replacement::Open(path)),
            Act::ForgetRecent(path) => self.forget_recent(&path),
            Act::ClearRecent => {
                self.recent.clear();
                self.save_recent();
            }
            Act::Open => self.ask_open_project(),
            Act::Save => match self.project.path.clone() {
                Some(c) => {
                    let _ = self.save(&c);
                }
                None => self.run(ctx, Act::SaveUnder),
            },
            Act::ExportVideo => {
                let r = self.project.history.graph().resolution();
                self.export_window.show_for(self.project.path.as_deref(), (r[0], r[1]));
            }
            Act::SaveUnder => self.ask_save_project(None),
            Act::CreateGamePanel => {
                let command = crate::performance_view::game_panel_command(self.project.history.graph());
                if let Err(e) = sync::apply(&mut self.project.history, command, None) {
                    self.report(e);
                }
            }
            Act::Undo => self.undo_now(),
            Act::Redo => self.redo_now(),
            Act::ToggleOutput(n) => {
                let f = self.outputs.entry(n).or_default();
                f.open = !f.open;
                f.fullscreen &= f.open;
            }
            Act::FullscreenOutput(n) => {
                let f = self.outputs.entry(n).or_default();
                f.open = true;
                f.fullscreen = !f.fullscreen;
            }
            Act::Fullscreen => {
                let nodes = self.nodes_output();
                let open: Vec<NodeId> = nodes.iter().copied().filter(|n| self.outputs.get(n).is_some_and(|f| f.open)).collect();
                let targets = if open.is_empty() { nodes.into_iter().take(1).collect() } else { open };
                let full = !targets.iter().all(|n| self.outputs.get(n).is_some_and(|f| f.fullscreen));
                for n in targets {
                    *self.outputs.entry(n).or_default() = WindowOutput { open: true, fullscreen: full };
                }
            }
            Act::OpenOutputs => {
                for n in self.nodes_output() {
                    self.outputs.entry(n).or_default().open = true;
                }
            }
            Act::ChooseScreen(n, i) => {
                let cmd = Command::SetParam { node: n, param: "screen".into(), value: ParamValue::Int(i) };
                if let Err(e) = apply(&mut self.project.history, cmd, None) {
                    self.report(e);
                }
            }
            Act::Redetect => self.screens = screens::detect(),
            Act::Projectors(n) => self.projectors.open(n, self.screens.len()),
            Act::Group => self.group_selection(),
            Act::Ungroup => self.ungroup(),
            Act::Arrange => self.arrange(),
            Act::Level(n) => self.go_at_level(n),
            Act::ExportComponent(c) => self.ask_export_component(c),
            Act::SaveComponent(c) => match library::save_in(self.project.history.graph(), c, &self.config.components()) {
                Ok(p) => self.report(projekt_i18n::t!("toast.component.saved_to_library", path = p.display())),
                Err(e) => self.report(e),
            },
            Act::Import(p) => self.import_path(&p),
            Act::ImportFile => self.ask_import_component(),
            Act::Copy => self.copy(ctx, false),
            Act::Cut => self.copy(ctx, true),
            Act::Paste => ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
            Act::Duplicate => self.duplicate(),
            Act::AllSelect => self.all_select(),
            Act::Wrap => self.wrap_selection(),
            Act::AddComment(kind) => {
                let c = self.transform.inverse() * self.rect_editor.center();
                let size = comment_size(kind);
                self.add_comment(kind, Pos2::new(c.x - size[0] / 2.0, c.y - size[1] / 2.0));
            }
            Act::Frame => self.frame(true),
            Act::All => self.frame(false),
            Act::TogglePause => self.toggle_pause(),
            Act::Help => self.help = !self.help,
            Act::SearchUpdate => self.search_update(),
            Act::PlayerPlayback(n) => self.command_player(n, "play", 0.0),
            Act::PlayerPause(n) => self.command_player(n, "pause", 0.0),
            Act::PlayerGo(n, t) => self.command_player(n, "seek", t),
            Act::AddNode(kind) => {
                let pos = self.editor_center();
                self.create_node(&kind, pos, None);
            }
            Act::Library => self.open_library(),
            Act::TreeDisplayed => {
                self.mep.left_open = true;
                self.mep.tab_left = crate::layout::Left::Tree;
            }
            Act::Resolution(resolution) => {
                if let Err(e) = apply(&mut self.project.history, Command::SetResolution { resolution }, None) {
                    self.report(e);
                }
            }
        }
    }

    /// Command sent to the audio Player (play, pause, seek to a position in seconds).
    fn command_player(&mut self, n: NodeId, name: &str, value: f32) {
        if let Err(e) = self.engine.command(n, name, value) {
            self.notify(Level::Warning, projekt_i18n::t!("toast.audio.player_error", e = e));
        }
    }

    /// Saves the displayed document to `path`. The error, already reported, is returned.
    fn save(&mut self, path: &std::path::Path) -> Result<(), String> {
        self.commit_typing();
        // The main project modified during a scene is saved into its own file.
        match save_document(&mut self.project, &mut self.main, Some(path)) {
            Ok(c) => {
                self.remember_recent(&c);
                self.report(projekt_i18n::t!("toast.project.saved", path = c.display()));
                Ok(())
            }
            Err(e) => {
                self.report(e.clone());
                Err(e)
            }
        }
    }

    fn validate_dialog(&mut self) {
        let Some(d) = self.dialog.take() else { return };
        let mut path = PathBuf::from(d.path.trim());
        if path.extension().is_none() {
            path.set_extension(PROJECT_EXTENSION);
        }
        if d.open {
            self.request_replacement(Replacement::Open(path));
        } else {
            self.save_then(&path, d.then);
        }
    }

    /// Saves to `path`, then resumes the action that was waiting for the save.
    fn save_then(&mut self, path: &std::path::Path, then: Option<Replacement>) {
        let error = self.save(path).err();
        if let Some(r) = then {
            if self.modified_open() {
                // Save failed: the question is asked again, with the error.
                self.ask_confirmation(r, error);
            } else {
                self.replace(r);
            }
        }
    }

    // ------------------------------------------------------ file explorer

    /// True (with a notification) if an explorer is already open: only one at a time.
    fn file_choice_pending(&mut self) -> bool {
        let pending = self.file_choice.is_some();
        if pending {
            self.notify(Level::Info, projekt_i18n::t!("toast.file_dialog.already_open"));
        }
        pending
    }

    /// Folder of the current project, otherwise Documents.
    fn dialog_directory(&self) -> Option<PathBuf> {
        file_dialogs::default_directory(self.project.path.as_deref(), dirs::document_dir())
    }

    fn ask_open_project(&mut self) {
        if self.file_choice_pending() {
            return;
        }
        let request = project_request(projekt_i18n::t!("dialog.project.open_title")).directory(self.dialog_directory());
        self.file_choice = Some((FileChoice::OpenProject, self.session, file_dialogs::open_file(request)));
    }

    fn ask_save_project(&mut self, then: Option<Replacement>) {
        if self.file_choice_pending() {
            // The confirmation stays on screen rather than losing the pending action.
            if let Some(r) = then {
                self.ask_confirmation(r, None);
            }
            return;
        }
        let name = self
            .project
            .path
            .as_deref()
            .and_then(Path::file_name)
            .map_or_else(|| DEFAULT_PROJECT_NAME.into(), |n| n.to_string_lossy().into_owned());
        let request = project_request(projekt_i18n::t!("dialog.project.save_title"))
            .directory(self.dialog_directory())
            .file_name(name)
            .extension(PROJECT_EXTENSION);
        self.file_choice = Some((FileChoice::SaveProject { then }, self.session, file_dialogs::save_file(request)));
    }

    fn ask_export_component(&mut self, c: NodeId) {
        if self.file_choice_pending() {
            return;
        }
        let name = self.project.history.graph().node(c).map(|n| n.name.clone()).unwrap_or_default();
        let request = component_request(projekt_i18n::t!("dialog.component.export_title"))
            .directory(self.dialog_directory())
            .file_name(format!("{}.{}", library::name_of_file(&name), projekt_graph::component::EXTENSION))
            .extension(projekt_graph::component::EXTENSION);
        self.file_choice = Some((FileChoice::ExportComponent(c), self.session, file_dialogs::save_file(request)));
    }

    /// Imports start in the library folder, if it exists.
    fn ask_import_component(&mut self) {
        if self.file_choice_pending() {
            return;
        }
        let directory = Some(self.config.components()).filter(|d| d.is_dir()).or_else(|| self.dialog_directory());
        let request = component_request(projekt_i18n::t!("dialog.component.import_title")).directory(directory);
        self.file_choice = Some((FileChoice::ImportComponent, self.session, file_dialogs::open_file(request)));
    }

    /// "Browse..." of a typed path window: explorer starting from the typed path.
    fn browse_field(&mut self, choice: FileChoice, typed: &str, save: bool) {
        if self.file_choice_pending() {
            return;
        }
        let typed = Path::new(typed.trim());
        let title = projekt_i18n::t!("file.dialog.choose");
        let (request, extension) = match choice {
            FileChoice::ProjectField => (project_request(title), PROJECT_EXTENSION),
            _ => (component_request(title), projekt_graph::component::EXTENSION),
        };
        let mut request = request.directory(file_dialogs::default_directory(Some(typed), dirs::document_dir()));
        let pending = if save {
            if let Some(name) = typed.file_name() {
                request = request.file_name(name.to_string_lossy());
            }
            file_dialogs::save_file(request.extension(extension))
        } else {
            file_dialogs::open_file(request)
        };
        self.file_choice = Some((choice, self.session, pending));
    }

    /// Applies the answer of the file explorer (every frame). Without an explorer, falls back to
    /// the window where the path is typed.
    fn receive_file_choice(&mut self) {
        let Some(outcome) = self.file_choice.as_ref().and_then(|(_, _, pending)| pending.poll()) else { return };
        let Some((choice, session, _)) = self.file_choice.take() else { return };
        // Asked for a document replaced since. Opening a project is about none: still valid.
        if session != self.session && !matches!(choice, FileChoice::OpenProject) {
            return match choice {
                FileChoice::SaveProject { then: Some(r) } => self.report_stale_save(&r),
                _ => self.report_stale_choice(&outcome),
            };
        }
        match outcome {
            Outcome::Chosen(path) => match choice {
                FileChoice::OpenProject => self.request_replacement(Replacement::Open(path)),
                FileChoice::SaveProject { then } => self.save_then(&path, then),
                FileChoice::ExportComponent(c) => self.export_component(c, &path),
                FileChoice::ImportComponent => self.import_path(&path),
                FileChoice::ProjectField => {
                    if let Some(d) = &mut self.dialog {
                        d.path = path.to_string_lossy().into_owned();
                    }
                }
                FileChoice::ComponentField => {
                    if let Some(d) = &mut self.component_dialog {
                        d.path = path.to_string_lossy().into_owned();
                    }
                }
            },
            Outcome::Cancelled => {
                if let FileChoice::SaveProject { then: Some(r) } = choice {
                    self.report_save_cancelled(&r);
                }
            }
            Outcome::Unavailable => {
                self.notify(Level::Warning, file_dialogs::unavailable_message());
                self.type_path(choice);
            }
        }
    }

    /// "Save as" given up: the action that was waiting for it does not happen.
    fn report_save_cancelled(&mut self, waiting: &Replacement) {
        self.report(match waiting {
            Replacement::Close => projekt_i18n::t!("toast.project.close_cancelled"),
            Replacement::New | Replacement::Open(_) => projekt_i18n::t!("toast.project.save_cancelled"),
        });
    }

    /// "Save as" asked for a document that is no longer open, whatever the answer: nothing is
    /// written and the action that was waiting for it does not happen.
    fn report_stale_save(&mut self, waiting: &Replacement) {
        self.notify(Level::Warning, match waiting {
            Replacement::Close => projekt_i18n::t!("toast.file_dialog.stale_close"),
            Replacement::New => projekt_i18n::t!("toast.file_dialog.stale_new"),
            Replacement::Open(_) => projekt_i18n::t!("toast.file_dialog.stale_open"),
        });
    }

    /// A path chosen for a document that is no longer open is not used, and the user is told.
    fn report_stale_choice(&mut self, outcome: &Outcome) {
        if matches!(outcome, Outcome::Chosen(_)) {
            self.notify(Level::Warning, projekt_i18n::t!("toast.file_dialog.document_replaced"));
        }
    }

    /// Fallback without a file explorer: opens the window where the path is typed.
    fn type_path(&mut self, choice: FileChoice) {
        let project = || {
            self.project
                .path
                .clone()
                .or_else(|| dirs::document_dir().map(|d| d.join(DEFAULT_PROJECT_NAME)))
                .unwrap_or_else(|| DEFAULT_PROJECT_NAME.into())
                .to_string_lossy()
                .into_owned()
        };
        match choice {
            FileChoice::OpenProject => self.dialog = Some(Dialog { open: true, path: project(), then: None }),
            FileChoice::SaveProject { then } => self.dialog = Some(Dialog { open: false, path: project(), then }),
            FileChoice::ExportComponent(c) => {
                let name = self.project.history.graph().node(c).map(|n| n.name.clone()).unwrap_or_default();
                let base = dirs::document_dir().unwrap_or_default().join(format!("{name}.{}", projekt_graph::component::EXTENSION));
                self.component_dialog = Some(ComponentDialog { exported: Some(c), path: base.to_string_lossy().into_owned() });
            }
            FileChoice::ImportComponent => {
                let base = self.config.components().join(format!("composant.{}", projekt_graph::component::EXTENSION));
                self.component_dialog = Some(ComponentDialog { exported: None, path: base.to_string_lossy().into_owned() });
            }
            // The window is already open.
            FileChoice::ProjectField | FileChoice::ComponentField => {}
        }
    }

    fn export_component(&mut self, c: NodeId, path: &std::path::Path) {
        match library::export_component(self.project.history.graph(), c, path) {
            Ok(p) => self.report(projekt_i18n::t!("toast.component.exported", path = p.display())),
            Err(e) => self.report(e),
        }
    }

    /// Commits the typing of the code windows to the graph (all of it if `force`).
    fn send_code(&mut self, force: bool) {
        for e in self.code_windows.flush(&mut self.project.history, Instant::now(), force) {
            self.report(e);
        }
    }

    // ------------------------------------------------------------ shortcuts

    /// Shortcuts that work everywhere (save, undo...). `text`: a text field, or a code window, has
    /// the keyboard: the keys are typed, not commands.
    fn shortcuts(&mut self, ctx: &egui::Context, text: bool) -> Vec<Act> {
        let mut actions = vec![];
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || (!text && i.consume_key(Modifiers::COMMAND, Key::Y)) {
                if !text {
                    actions.push(Act::Redo);
                }
            } else if !text && i.consume_key(Modifiers::COMMAND, Key::Z) {
                actions.push(Act::Undo);
            }
            if i.consume_key(Modifiers::COMMAND, Key::S) {
                actions.push(Act::Save);
            }
            if i.consume_key(Modifiers::COMMAND, Key::O) {
                actions.push(Act::Open);
            }
            if i.consume_key(Modifiers::COMMAND, Key::N) {
                actions.push(Act::New);
            }
            if i.key_pressed(Key::F11) {
                actions.push(Act::Fullscreen);
            }
            if i.consume_key(Modifiers::NONE, Key::F1)
                || (!text
                    && i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::Text(t) if t == "?")))
            {
                actions.push(Act::Help);
            }
            if i.consume_key(Modifiers::COMMAND, Key::B) {
                actions.push(Act::Library);
            }
            if i.consume_key(Modifiers::COMMAND, Key::E) {
                actions.push(Act::TreeDisplayed);
            }
            if !text && i.consume_key(Modifiers::NONE, Key::Space) {
                actions.push(Act::TogglePause);
            }
        });
        actions
    }

    /// Nodes targeted by group operations (copy, duplicate, delete, group...):
    /// those of the selection that are in the displayed component.
    fn nodes_selected(&self) -> Vec<NodeId> {
        let g = self.project.history.graph();
        let level = self.level();
        self.selection.iter().copied().filter(|n| g.node(*n).is_some_and(|x| x.parent == level)).collect()
    }

    /// Copies the selection to the system clipboard (JSON); `cut` then deletes it.
    fn copy(&mut self, ctx: &egui::Context, cut: bool) {
        let ids = self.nodes_selected();
        match clipboard::copy(self.project.history.graph(), &ids) {
            Some(p) => {
                ctx.copy_text(p.to_json());
                self.report(projekt_i18n::t!("toast.copy.copied", count = p.nodes.len()));
                if cut {
                    self.delete_selection();
                }
            }
            None => self.report(projekt_i18n::t!("toast.copy.nothing")),
        }
    }

    /// Mouse position in graph coordinates (editor center by default).
    fn point_graph(&self, ctx: &egui::Context) -> [f32; 2] {
        let screen = ctx.input(|i| i.pointer.hover_pos()).filter(|p| self.rect_editor.contains(*p)).unwrap_or(self.rect_editor.center());
        let p = self.transform.inverse() * screen;
        [p.x, p.y]
    }

    /// Pastes a clipboard text: a single batch, hence a single undo.
    fn paste(&mut self, ctx: &egui::Context, text: &str) {
        let Some(clipboard) = Clipboard::from_json(text) else {
            self.report(projekt_i18n::t!("toast.paste.not_projekt"));
            return;
        };
        let anchor = self.point_graph(ctx);
        let level = self.level();
        self.apply_paste(clipboard::command_paste_in(self.project.history.graph(), &clipboard, anchor, level));
    }

    fn duplicate(&mut self) {
        let ids = self.nodes_selected();
        self.apply_paste(clipboard::command_duplicate(self.project.history.graph(), &ids, [40.0, 40.0]));
    }

    fn apply_paste(&mut self, pasted: Option<(Command, Vec<NodeId>)>) {
        let Some((cmd, ids)) = pasted else { return };
        match apply(&mut self.project.history, cmd, None) {
            Ok(_) => {
                self.selection_manual = ids.clone();
                self.selection = ids;
            }
            Err(e) => self.report(e),
        }
    }

    fn all_select(&mut self) {
        self.selection_manual = self.project.history.graph().children(self.level()).map(|n| n.id).collect();
        self.selection = self.selection_manual.clone();
    }

    fn wrap_selection(&mut self) {
        let ids = self.nodes_selected();
        match sync::command_wrap(self.project.history.graph(), &ids, &projekt_i18n::t!("editor.frame.default_name")) {
            Some(cmd) => {
                if let Err(e) = apply(&mut self.project.history, cmd, None) {
                    self.report(e);
                }
            }
            None => self.report(projekt_i18n::t!("toast.frame.select_nodes")),
        }
    }

    /// Frames the selection (or everything if `selection` is false or nothing is selected).
    fn frame(&mut self, selection: bool) {
        self.frame_view(selection, false);
    }

    /// Like [`Self::frame`]; `readable` (opening a project or a component) keeps the node texts
    /// readable rather than fitting everything (see [`view::framing`]).
    fn frame_view(&mut self, selection: bool, readable: bool) {
        let g = self.project.history.graph();
        let level = self.level();
        let ids: Vec<NodeId> = match (selection, self.nodes_selected()) {
            (true, s) if !s.is_empty() => s,
            _ => g.children(level).map(|n| n.id).collect(),
        };
        let mut bbox = sync::bbox_nodes(g, &ids);
        if !selection || self.selection.is_empty() {
            for c in g.comments().filter(|c| c.parent == level) {
                let (a, b) = (c.position, [c.position[0] + c.size[0], c.position[1] + c.size[1]]);
                bbox = Some(match bbox {
                    None => (a, b),
                    Some((m, x)) => ([m[0].min(a[0]), m[1].min(a[1])], [x[0].max(b[0]), x[1].max(b[1])]),
                });
            }
        }
        let area = self.rect_editor;
        if area.width() < 10.0 || area.height() < 10.0 {
            return;
        }
        let Some((min, max)) = bbox else {
            // Empty level: view at scale 1, graph origin at the center (the first nodes
            // must not appear at a zoom left over from another level).
            if !selection {
                self.target_view = Some(TSTransform::new(area.center().to_vec2(), 1.0));
            }
            return;
        };
        self.target_view = Some(view::framing(area, min, max, readable));
    }

    /// Previews toolbar: mode (remembered) and project animation pause.
    fn window_help(&mut self, ctx: &egui::Context) {
        // First window of the frame: records the area the floating windows may cover (the full
        // width, between the tabs row and the status bar), see `theme::Floating`.
        let content = ctx.content_rect();
        let y = if self.tab == Tab::Editor && !self.performance.active && self.rect_editor.is_positive() {
            self.rect_editor.y_range()
        } else {
            // Another tab, or the performance view: the editor rectangle is stale.
            self.rect_work_y.unwrap_or_else(|| content.y_range())
        };
        theme::set_work_area(ctx, Rect::from_x_y_ranges(content.x_range(), y));
        if self.help && !help::window(ctx) {
            self.help = false;
        }
    }

    fn delete_selection(&mut self) {
        let ids = self.nodes_selected();
        if ids.is_empty() {
            return;
        }
        // Typing still pending belongs to the node: committed first, an undo brings it back.
        self.send_code(true);
        let cmd = sync::command_delete(&ids);
        match apply(&mut self.project.history, cmd, None) {
            Ok(_) => {
                self.selection.clear();
                self.selection_manual.clear();
            }
            Err(e) => self.report(e),
        }
    }

    // ------------------------------------------------------------------ views

    fn menu(&mut self, ui: &mut egui::Ui) -> Vec<Act> {
        use projekt_i18n::t;
        let mut actions = vec![];
        // Entry with its shortcut in the right column: pushes `act` and closes the menu.
        let entry = |ui: &mut egui::Ui, actions: &mut Vec<Act>, text: String, shortcut: Option<&str>, enabled: bool, act: Act| {
            if theme::menu_item(ui, &text, shortcut, enabled).clicked() {
                actions.push(act);
                ui.close();
            }
        };
        egui::MenuBar::new().ui(ui, |ui| {
            theme::menu_padding(ui);
            ui.menu_button(t!("menu.file.title"), |ui| {
                theme::menu_padding(ui);
                entry(ui, &mut actions, t!("menu.file.new"), Some(&t!("menu.shortcut.new")), true, Act::New);
                entry(ui, &mut actions, t!("menu.file.open"), Some(&t!("menu.shortcut.open")), true, Act::Open);
                ui.menu_button(t!("menu.file.recent.title"), |ui| {
                    theme::menu_padding(ui);
                    ui.set_min_width(recent::MENU_WIDTH);
                    let entries = self.recent.entries().to_vec();
                    if entries.is_empty() {
                        theme::menu_note(ui, &t!("menu.file.recent.empty"));
                    }
                    for path in &entries {
                        let width = ui.available_width();
                        let exists = self.recent_existence.is_file(path, Instant::now());
                        match recent::row(ui, path, exists, width) {
                            Some(RowAction::Open(p)) => {
                                actions.push(Act::OpenRecent(p));
                                ui.close();
                            }
                            Some(RowAction::Remove(p)) => actions.push(Act::ForgetRecent(p)),
                            None => {}
                        }
                    }
                    if !entries.is_empty() {
                        ui.separator();
                        if ui.button(t!("menu.file.recent.clear")).clicked() {
                            actions.push(Act::ClearRecent);
                            ui.close();
                        }
                    }
                });
                ui.separator();
                entry(ui, &mut actions, t!("menu.file.save"), Some(&t!("menu.shortcut.save")), true, Act::Save);
                entry(ui, &mut actions, t!("menu.file.save_as"), None, true, Act::SaveUnder);
                ui.separator();
                if ui.button(t!("export.menu.item")).on_hover_text(t!("export.menu.tooltip")).clicked() {
                    actions.push(Act::ExportVideo);
                    ui.close();
                }
            });
            ui.menu_button(t!("menu.edit.title"), |ui| {
                theme::menu_padding(ui);
                let (undo, redo) = (self.project.history.can_undo(), self.project.history.can_redo());
                entry(ui, &mut actions, t!("menu.edit.undo"), Some(&t!("menu.shortcut.undo")), undo, Act::Undo);
                entry(ui, &mut actions, t!("menu.edit.redo"), Some(&t!("menu.shortcut.redo")), redo, Act::Redo);
                ui.separator();
                let has_selection = !self.selection.is_empty();
                entry(ui, &mut actions, t!("menu.edit.copy_item"), Some(&t!("menu.shortcut.copy")), has_selection, Act::Copy);
                entry(ui, &mut actions, t!("menu.edit.cut_item"), Some(&t!("menu.shortcut.cut")), has_selection, Act::Cut);
                entry(ui, &mut actions, t!("menu.edit.paste"), Some(&t!("menu.shortcut.paste")), true, Act::Paste);
                entry(ui, &mut actions, t!("menu.edit.duplicate"), Some(&t!("menu.shortcut.duplicate")), has_selection, Act::Duplicate);
                ui.separator();
                entry(ui, &mut actions, t!("menu.edit.select_all"), Some(&t!("menu.shortcut.select_all")), true, Act::AllSelect);
                entry(ui, &mut actions, t!("menu.edit.arrange"), Some(&t!("menu.shortcut.arrange")), true, Act::Arrange);
                ui.separator();
                entry(ui, &mut actions, t!("menu.edit.frame_selection"), None, has_selection, Act::Wrap);
                entry(ui, &mut actions, t!("menu.edit.add_note"), None, true, Act::AddComment(CommentKind::Note));
                entry(ui, &mut actions, t!("menu.edit.add_frame"), None, true, Act::AddComment(CommentKind::Frame));
            });
            ui.menu_button(t!("menu.view.title"), |ui| {
                theme::menu_padding(ui);
                // Actions first, then the panels and windows shown or hidden, then the framing.
                for (text, shortcut, act, help) in [
                    (t!("menu.view.library.label"), t!("menu.shortcut.library"), Act::Library, t!("menu.view.library.tooltip")),
                    (t!("menu.view.tree.label"), t!("menu.shortcut.tree"), Act::TreeDisplayed, t!("menu.view.tree.tooltip")),
                ] {
                    if theme::menu_item(ui, &text, Some(&shortcut), true).on_hover_text(help).clicked() {
                        actions.push(act);
                        ui.close();
                    }
                }
                ui.separator();
                theme::menu_checkbox(ui, &mut self.mep.left_open, &t!("menu.view.left_panel.label")).on_hover_text(t!("menu.view.left_panel.tooltip"));
                theme::menu_checkbox(ui, &mut self.show_costs, &t!("menu.view.gpu_cost.label")).on_hover_text(t!("menu.view.gpu_cost.tooltip"));
                theme::menu_checkbox(ui, &mut self.window_performance, &t!("menu.view.performance_panel.label"))
                    .on_hover_text(t!("menu.view.performance_panel.tooltip"));
                theme::menu_checkbox(ui, &mut self.cues.open, &t!("menu.view.cues_panel.label")).on_hover_text(t!("menu.view.cues_panel.tooltip"));
                theme::menu_checkbox(ui, &mut self.panels.open, &t!("menu.view.panels.label")).on_hover_text(t!("menu.view.panels.tooltip"));
                ui.separator();
                entry(ui, &mut actions, t!("menu.view.frame_selection"), Some(&t!("menu.shortcut.frame_selection")), true, Act::Frame);
                entry(ui, &mut actions, t!("menu.view.frame_all"), Some(&t!("menu.shortcut.frame_all")), true, Act::All);
            });
            ui.menu_button(t!("menu.help.title"), |ui| {
                theme::menu_padding(ui);
                if theme::menu_item(ui, &t!("menu.help.shortcuts.label"), Some(&t!("menu.shortcut.help")), true)
                    .on_hover_text(t!("menu.help.shortcuts.tooltip"))
                    .clicked()
                {
                    actions.push(Act::Help);
                    ui.close();
                }
                ui.separator();
                if ui.button(t!("menu.help.open_journal.label")).on_hover_text(t!("menu.help.open_journal.tooltip")).clicked() {
                    if let Err(e) = crate::journal::open_folder() {
                        self.report(t!("toast.journal.open_failed", error = e));
                    }
                    ui.close();
                }
                if ui
                    .button(t!("menu.help.copy_audio_diagnostic.label"))
                    .on_hover_text(t!("menu.help.copy_audio_diagnostic.tooltip"))
                    .clicked()
                {
                    self.request_audio_diagnostic(ui.ctx());
                    ui.close();
                }
                ui.separator();
                if ui
                    .add_enabled(!self.maj.check_in_progress() && !self.maj.installing(), egui::Button::new(t!("menu.help.check_updates.label")))
                    .on_hover_text(t!("menu.help.check_updates.tooltip"))
                    .clicked()
                {
                    actions.push(Act::SearchUpdate);
                    ui.close();
                }
                let mut verify = self.maj.prefs.verify;
                if theme::menu_checkbox(ui, &mut verify, &t!("menu.help.auto_check.label"))
                    .on_hover_text(t!("menu.help.auto_check.tooltip"))
                    .changed()
                    && let Err(e) = self.maj.set_check(verify)
                {
                    self.report(e);
                }
                ui.separator();
                // The version is at the right of the status bar, not repeated here.
                self.menu_language(ui);
            });
            ui.menu_button(t!("menu.component.title"), |ui| {
                theme::menu_padding(ui);
                let g = self.project.history.graph();
                let selection = self.nodes_selected();
                let component = selection.iter().copied().find(|n| g.is_component(*n));
                let parent = self.level().map(|c| g.parent_of(c));
                entry(ui, &mut actions, t!("menu.component.group"), Some(&t!("menu.shortcut.group")), !selection.is_empty(), Act::Group);
                for (text, shortcut, act) in [
                    (t!("menu.component.ungroup"), Some(t!("menu.shortcut.ungroup")), component.map(|_| Act::Ungroup)),
                    (t!("menu.component.enter"), None, component.map(|c| Act::Level(Some(c)))),
                    (t!("menu.component.save_to_library"), None, component.map(Act::SaveComponent)),
                    (t!("menu.component.export"), None, component.map(Act::ExportComponent)),
                ] {
                    if theme::menu_item(ui, &text, shortcut.as_deref(), act.is_some()).clicked()
                        && let Some(a) = act
                    {
                        actions.push(a);
                        ui.close();
                    }
                }
                if let Some(parent) = parent {
                    entry(ui, &mut actions, t!("menu.component.go_up"), None, true, Act::Level(parent));
                }
                ui.separator();
                theme::menu_section(ui, &t!("menu.component.library"));
                let list = library::list(&self.config.components());
                if list.is_empty() {
                    theme::menu_note(ui, &t!("menu.component.library_empty"));
                }
                for e in list {
                    if ui.button(&e.name).on_hover_text(e.path.display().to_string()).clicked() {
                        actions.push(Act::Import(e.path));
                        ui.close();
                    }
                }
                ui.separator();
                entry(ui, &mut actions, t!("menu.component.import"), None, true, Act::ImportFile);
            });
            ui.menu_button(t!("menu.projection.title"), |ui| {
                theme::menu_padding(ui);
                let g = self.project.history.graph();
                let source = self.nodes_selected().into_iter().find(|n| {
                    g.outputs_of(*n).iter().any(|p| p.type_ == PortType::Texture)
                });
                if ui
                    .add_enabled(source.is_some(), egui::Button::new(t!("menu.projection.multi_projector")))
                    .on_hover_text(t!("menu.projection.multi_projector_tooltip"))
                    .on_disabled_hover_text(t!("menu.projection.multi_projector_tooltip"))
                    .clicked()
                    && let Some(n) = source
                {
                    actions.push(Act::Projectors(n));
                    ui.close();
                }
                self.calibration.menu_item(ui);
            });
            ui.menu_button(t!("menu.output.title"), |ui| {
                theme::menu_padding(ui);
                let g = self.project.history.graph();
                let outputs = self.nodes_output();
                theme::menu_section(ui, &t!("menu.output.windows.title"));
                if outputs.is_empty() {
                    theme::menu_note(ui, &t!("menu.output.no_screen_node"));
                }
                for n in &outputs {
                    let f = self.outputs.get(n).copied().unwrap_or_default();
                    theme::menu_indented(ui, |ui| {
                        let mut open = f.open;
                        let name = g.path(*n).unwrap_or_default();
                        if ui.checkbox(&mut open, name).on_hover_text(t!("menu.output.windows.tooltip")).changed() {
                            actions.push(Act::ToggleOutput(*n));
                        }
                        let mut full = f.fullscreen;
                        if ui.checkbox(&mut full, t!("menu.output.fullscreen")).changed() {
                            actions.push(Act::FullscreenOutput(*n));
                        }
                        if let Some(i) = choice_screen(ui, ("screen-menu", n.0), &self.screens, self.screen_of(*n)) {
                            actions.push(Act::ChooseScreen(*n, i));
                        }
                    });
                }
                if !outputs.is_empty() {
                    entry(ui, &mut actions, t!("menu.output.open_all"), None, true, Act::OpenOutputs);
                    entry(ui, &mut actions, t!("menu.output.fullscreen_shortcut"), Some(&t!("menu.shortcut.fullscreen")), true, Act::Fullscreen);
                }
                ui.separator();
                theme::menu_section(ui, &t!("menu.output.detected_screens"));
                for e in &self.screens {
                    theme::menu_note(ui, &e.label());
                }
                if ui.button(t!("menu.output.detect_screens")).clicked() {
                    actions.push(Act::Redetect);
                }
                ui.separator();
                theme::menu_section(ui, &t!("menu.output.resolution.title"));
                let current = g.resolution();
                for r in RESOLUTIONS {
                    if theme::menu_radio(ui, current == r, &format!("{}x{}", r[0], r[1])).clicked() && current != r {
                        actions.push(Act::Resolution(r));
                    }
                }
            });
        });
        actions
    }

    /// Status bar: what the project is (revision, nodes, links), how the rendering goes (GPU time,
    /// output frame rate, nodes in error), what this instance cannot do (ports held by another
    /// instance), the graphics adapter, and the version on the right. The Ableton state and the
    /// transport are in the tool bar only: one place per information.
    fn bar_state(&mut self, ui: &mut egui::Ui) {
        use projekt_i18n::t;
        let ports = self.ports_shown_in_status();
        ui.horizontal(|ui| {
            theme::bar_spacing(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                theme::bar_spacing(ui);
                self.indicator_version(ui);
                theme::bar_separator(ui);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    theme::bar_spacing(ui);
                    let g = self.project.history.graph();
                    let soft = |text: String| RichText::new(text).small().color(theme::TEXT_SOFT);
                    let revision = format!("{} {}", t!("status.revision.label"), g.revision());
                    ui.label(soft(revision)).on_hover_text(t!("status.revision.tooltip"));
                    theme::bar_separator(ui);
                    let counts = format!(
                        "{} · {}",
                        t!("status.nodes.label", count = g.nodes().count()),
                        t!("status.links.label", count = g.links().count())
                    );
                    let help = format!("{}\n{}", t!("status.nodes.tooltip"), t!("status.links.tooltip"));
                    ui.label(soft(counts)).on_hover_text(help);
                    theme::bar_separator(ui);
                    self.indicator_gpu(ui);
                    self.indicator_errors(ui);
                    if !ports.is_empty() {
                        theme::bar_separator(ui);
                        let text = t!("status.port.busy.label", ports = ports.join(", "));
                        ui.label(RichText::new(text).small().color(theme::WARNING)).on_hover_text(t!("status.port.busy.tooltip"));
                    }
                    theme::bar_separator(ui);
                    // Last: the least useful, shortened first when the bar is narrow.
                    let adapter = format!("{}\n{}", self.adapter, t!("status.gpu.tooltip"));
                    ui.add(egui::Label::new(soft(self.adapter.clone())).truncate()).on_hover_text(adapter);
                });
            });
        });
        // Notifications stack in the bottom right corner of the editor, a gutter inside it: above
        // this bar and left of the parameters panel, never over them. Other tabs: the same place,
        // from the panel widths. The startup warnings of the busy ports are withdrawn: the bar
        // shows them for as long as they hold.
        let ctx = ui.ctx().clone();
        let screen = ctx.content_rect();
        let corner = if self.tab == Tab::Editor && self.rect_editor.is_positive() {
            self.rect_editor.right_bottom()
        } else {
            pos2(screen.right() - self.mep.right - theme::SPACE_M, ui.max_rect().top() - theme::SPACE_M)
        };
        let insets = vec2(screen.right() - corner.x, screen.bottom() - corner.y) + vec2(theme::SPACE_M, theme::SPACE_M);
        self.toasts.set_insets(ctx.cumulative_frame_nr(), insets);
        if !self.ports_occupied.is_empty() {
            let link = self.binding_error.clone().filter(|_| self.ports_occupied.contains(&"Link"));
            let mcp = mcp::prefix_other_instance();
            self.toasts.withdraw(|text| Some(text) == link.as_deref() || text.starts_with(&mcp));
        }
    }

    /// Ports held by another instance that the status bar lists. The Link port is left to the
    /// Ableton indicator of the tool bar when the transport is Ableton: it shows it there.
    fn ports_shown_in_status(&self) -> Vec<&'static str> {
        let ableton_shown = self.source_effective() == SourceTransport::Ableton;
        self.ports_occupied.iter().copied().filter(|p| !(ableton_shown && *p == "Link")).collect()
    }

    /// Nodes in error, in the status bar: their count, a click goes to the first one. Nothing
    /// when every node evaluates.
    fn indicator_errors(&mut self, ui: &mut egui::Ui) {
        let g = self.project.history.graph();
        let errors: Vec<(NodeId, String)> = g.nodes().filter(|n| self.engine.error(n.id).is_some()).map(|n| (n.id, n.name.clone())).collect();
        let Some((first, name)) = errors.first().cloned() else { return };
        theme::bar_separator(ui);
        let text = if errors.len() == 1 {
            projekt_i18n::t!("status.errors.one")
        } else {
            projekt_i18n::t!("status.errors.many", count = errors.len())
        };
        let text = RichText::new(text).small().color(theme::ERROR_TEXT);
        if theme::bar_status(ui, theme::ERROR, text, false, &projekt_i18n::t!("status.errors.tooltip", name = name)).clicked() {
            self.go_at_node(first);
        }
    }

    /// Version of the application, at the right of the status bar. A click does what
    /// Help > "Check for updates" does, and is refused while a check or an installation runs.
    fn indicator_version(&mut self, ui: &mut egui::Ui) {
        let busy = self.maj.check_in_progress() || self.maj.installing();
        let latest = self.maj.available.as_ref().map(|m| m.version.clone());
        let ind = crate::update::indicator::indicator(crate::version(), latest.as_deref(), busy);
        let color = if ind.accent { theme::ACCENT } else { theme::TEXT_SOFT };
        let button = egui::Button::new(RichText::new(ind.text.as_str()).small().color(color)).frame(false);
        if ui.add_enabled(ind.clickable, button).on_hover_text(ind.tooltip.as_str()).clicked() {
            self.search_update();
        }
        if ind.busy {
            ui.spinner();
        }
    }

    /// GPU time per frame and real output frame rate (distinct from the UI's), in mono: the
    /// values change every frame and must not make the bar jitter. A click shows or hides the
    /// performance panel.
    fn indicator_gpu(&mut self, ui: &mut egui::Ui) {
        let output = self.engine.output_frame_rate();
        let (text, color) = match (self.engine.gpu_timing_available(), self.engine.gpu_frame()) {
            (true, Some(d)) => {
                let ms = d.as_secs_f32() * 1000.0;
                // Current frame entirely reused (pause, static scene): old value.
                let old = if self.engine.gpu_frame_current() { String::new() } else { projekt_i18n::t!("status.gpu.last_measure") };
                let text = projekt_i18n::t!("status.gpu.measure", ms = format!("{ms:5.2}"), old = old, output = format!("{output:3.0}"));
                (text, crate::performance::color_part(crate::performance::part_budget(ms)))
            }
            (true, None) => (projekt_i18n::t!("status.gpu.measuring"), theme::TEXT_SOFT),
            (false, _) => (projekt_i18n::t!("status.gpu.unavailable", output = format!("{output:3.0}")), theme::TEXT_SOFT),
        };
        let response = ui.selectable_label(self.window_performance, RichText::new(text).monospace().color(color));
        let tip = projekt_i18n::t!("status.gpu.tooltip_long", fps = format!("{:.0}", self.fps), mode = self.engine.gpu_timing_mode());
        if response.on_hover_text(tip).clicked() {
            self.window_performance = !self.window_performance;
        }
    }

    /// "Tree" panel: the project tree (components and nodes), with search. A click
    /// on a node goes to it and frames it; a click on a component enters it. The icon of the
    /// open component is in accent color.
    fn tree(&mut self, ui: &mut egui::Ui) {
        ui.add(
            egui::TextEdit::singleline(&mut self.search_tree)
                .margin(theme::FIELD_MARGIN)
                .hint_text(projekt_i18n::t!("editor.search.hint"))
                .desired_width(f32::INFINITY),
        );
        ui.add_space(theme::SPACE_XS);
        let current = self.level();
        let selection = self.selection.clone();
        let g = self.project.history.graph();
        let filter = self.search_tree.trim().to_lowercase();
        let mut go: Option<NodeId> = None;
        let mut root = false;
        let mut lines: Vec<(NodeId, String, Rect)> = Vec::new();
        let gui_test = self.gui_test.is_some();
        theme::scroll_list(ui, "tree", |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if filter.is_empty() {
                let (r, rect) = theme::list_row(ui, current.is_none(), egui::Sense::click());
                let color = if current.is_none() { theme::ACCENT } else { theme::TEXT };
                theme::list_text(ui, rect, rect.left() + theme::SPACE_XS, &projekt_i18n::t!("panel.tree.project"), color);
                if r.clicked() {
                    root = true;
                }
                line_tree(ui, g, None, current, &selection, 0, &mut go, &mut lines, gui_test);
            } else {
                let mut found: Vec<(NodeId, String)> = g
                    .nodes()
                    .filter(|n| n.name.to_lowercase().contains(&filter))
                    .map(|n| (n.id, g.path(n.id).unwrap_or_else(|| n.name.clone())))
                    .collect();
                found.sort_by(|a, b| a.1.cmp(&b.1));
                if found.is_empty() {
                    ui.add(egui::Label::new(egui::RichText::new(projekt_i18n::t!("panel.tree.no_result")).color(theme::TEXT_SOFT)).wrap());
                }
                for (id, path) in found {
                    let (r, rect) = theme::list_row(ui, selection.contains(&id), egui::Sense::click());
                    // No fold arrow in the results: a click anywhere on the line navigates.
                    let x = tree_icon(ui, g, id, rect, 0, None);
                    if theme::list_text(ui, rect, x, &path, theme::TEXT) {
                        r.clone().on_hover_text(&path);
                    }
                    if gui_test && let Some(n) = g.node(id) {
                        lines.push((id, n.name.clone(), r.rect));
                    }
                    if r.clicked() {
                        go = Some(id);
                    }
                }
            }
            ui.add_space(theme::SPACE_M);
        });
        self.lines_tree = lines;
        if root {
            self.go_at_level(None);
        } else if let Some(n) = go {
            if self.project.history.graph().is_component(n) {
                self.go_at_level(Some(n));
                self.selection_manual.clear();
            } else {
                self.go_at_node(n);
            }
        }
    }

    /// Floating "Up" button at the top left of the editor, inside a component.
    fn button_up(&mut self, ctx: &egui::Context) {
        self.rect_up = None;
        if self.tab != Tab::Editor || self.level().is_none() || self.rect_editor.width() < 10.0 {
            return;
        }
        let name = self.level().and_then(|c| self.project.history.graph().node(c)).map(|n| n.name.clone()).unwrap_or_default();
        let r = egui::Area::new(egui::Id::unique("up-button"))
            .order(egui::Order::Foreground)
            .fixed_pos(self.rect_editor.left_top() + vec2(theme::SPACE_L, theme::SPACE_L))
            .show(ctx, |ui| {
                theme::frame_popup()
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            theme::icon_component(ui, theme::ACCENT);
                            ui.label(egui::RichText::new(&name).strong());
                            ui.button(projekt_i18n::t!("panel.tree.go_up.label")).on_hover_text(projekt_i18n::t!("panel.tree.go_up.tooltip"))
                        })
                        .inner
                    })
                    .inner
            });
        self.rect_up = self.gui_test.is_some().then_some(r.inner.rect);
        if r.inner.clicked() {
            self.up();
        }
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let id = egui::Id::unique(("projekt-snarl", self.level().map(|n| n.0)));
        let mut message = None;
        let mut enter = None;
        let level = self.level();
        // Editor area on screen, taken BEFORE the widget: the `rect` of the
        // SnarlWidget response can be infinite (content), which broke the framing on entering a
        // component (infinite translation, black editor).
        let area_editor = ui.available_rect_before_wrap();
        self.rect_editor = area_editor;
        // Requested framing (entering a level, selection from the tree): set before
        // the editor, so that the first frame of the level is already framed and animated.
        let mut framing_auto_request = false;
        if self.frame_all && self.rect_editor.width() > 10.0 {
            self.frame_all = false;
            let focus = self.focus_after.take().is_some();
            self.frame_view(focus, !focus);
            if let (Some(incoming), Some(target)) = (self.transition.take(), self.target_view) {
                let start = view::zoom_around(target, self.rect_editor.center(), if incoming { 0.4 } else { 2.4 });
                self.animation_view.start(start, target);
            }
            framing_auto_request = !focus;
        }
        let mut requests: Vec<view::Request> = Vec::new();
        self.lasso.begin_frame();
        let mut titles = self.gui_test.as_ref().map(|_| Vec::new());
        let mut frames = self.gui_test.as_ref().map(|_| Vec::new());
        let mut clicked_node = None;
        {
            let mut view = View {
                history: &mut self.project.history,
                engine: &self.engine,
                previews: &self.previews,
                gesture: self.gesture,
                message: &mut message,
                search: &mut self.search_menu,
                transform: &mut self.transform,
                animation: &mut self.animation_view,
                ctx: ui.ctx().clone(),
                target: &mut self.target_view,
                curves: &self.curves,
                time: self.settings.clock.time(Instant::now()),
                highlighted: &self.selection_manual,
                level,
                enter: &mut enter,
                titles: titles.as_mut(),
                clicked_node: &mut clicked_node,
                frames: frames.as_mut(),
                requests: &mut requests,
                lasso: &mut self.lasso,
                pinned: &self.pinned,
                show_costs: self.show_costs,
                silences: &self.silences,
                area: area_editor,
                cache: &mut self.node_cache,
            };
            SnarlWidget::new().id(id).style(view::style_editor()).show(&mut self.mirror.snarl, &mut view, ui)
        };
        if let (Some(titles), Some(frames)) = (titles.as_ref(), frames.take()) {
            let g = self.project.history.graph();
            let state = gui_test::State {
                panel: self.panel_node().and_then(|n| g.node(n)).map(|n| n.name.clone()),
                level: self.level().and_then(|c| g.node(c)).map_or_else(|| projekt_i18n::t!("panel.tree.project"), |n| n.name.clone()),
                frames,
                tree: self.lines_tree.clone(),
                up: self.rect_up,
                ableton: self.rect_ableton,
                source_audio: self.rect_source_audio,
            };
            gui_test::publish_canvas(ui.ctx(), area_editor);
            if let Some(gui_test) = self.gui_test.as_mut()
                && let Err(e) = gui_test.write_state(area_editor, ui.ctx().pixels_per_point(), self.transform.scaling, titles, &state)
            {
                eprintln!("test helper: {e}");
            }
        }
        if let Some(m) = message {
            self.report(m);
        }
        let ctx_requests = ui.ctx().clone();
        let next = self.process_requests(&ctx_requests, requests);
        for a in next {
            self.run(&ctx_requests, a);
        }
        if framing_auto_request {
            self.framing_auto = Some((self.rect_editor, 30));
        } else if let Some((area, remains)) = self.framing_auto {
            let action = ui.ctx().input(|i| {
                i.pointer.any_down() || i.smooth_scroll_delta != egui::Vec2::ZERO || i.zoom_delta() != 1.0 || !i.keys_down.is_empty()
            });
            if action || remains == 0 {
                self.framing_auto = None;
            } else {
                if area != self.rect_editor {
                    self.frame_view(false, true);
                }
                self.framing_auto = Some((self.rect_editor, remains - 1));
                ui.ctx().request_repaint();
            }
        }
        if let Some(c) = enter {
            self.go_at_level(Some(c));
            return;
        }
        // Moves done with the mouse: one MoveNode per node, grouped by gesture.
        let g = self.project.history.graph();
        self.selection_manual.retain(|n| g.node(*n).is_some());
        if let Err(e) = sync::apply_moves(&mut self.project.history, &self.mirror, self.gesture, &self.selection_manual) {
            self.report(e);
        }
        let from_editor: Vec<NodeId> = egui_snarl::ui::get_selected_nodes(id, ui.ctx())
            .into_iter()
            .filter_map(|s| self.mirror.snarl.get_node(s).copied())
            .collect();
        let (button, click, shift) = ui.input(|i| (i.pointer.any_down(), i.pointer.primary_clicked(), i.modifiers.shift));
        if from_editor != self.selection_editor {
            // Dragging a node of the manual selection: the group stays selected.
            let drag = button && !from_editor.is_empty() && from_editor.iter().all(|n| self.selection_manual.contains(n));
            if !drag {
                self.selection_manual.clear();
            }
            self.selection_editor = from_editor.clone();
        } else if click && !shift && ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| self.rect_editor.contains(p)) {
            // Click in the void: the editor had nothing to deselect, the manual selection does.
            self.selection_manual.clear();
        }
        // Click anywhere on a node (header, body, preview): it takes the parameters
        // panel, without requiring a precise selection. Shift+click stays with the editor, and a click
        // on a node of a multiple selection keeps it (to move or edit it together).
        if let Some(n) = clicked_node
            && !shift
            && self.rect_editor.contains(ui.input(|i| i.pointer.interact_pos()).unwrap_or(Pos2::ZERO))
            && !from_editor.contains(&n)
            && !self.selection_manual.contains(&n)
        {
            self.selection_manual = vec![n];
        }
        // Lasso (right drag on the empty graph): selects the nodes it touches, drawn over the graph.
        let ctx = ui.ctx().clone();
        if let Some((mode, hit)) = self.lasso.track(&ctx, self.rect_editor, self.transform) {
            self.selection_manual = mode.apply(&self.selection, &hit);
        }
        let layer = egui::LayerId::new(egui::Order::Foreground, ui.scope_id().with("projekt-lasso"));
        self.lasso.paint(&ctx.layer_painter(layer).with_clip_rect(self.rect_editor));
        // A node that was just created (menu, Tab search, paste) takes the focus.
        self.focus_new_node();
        self.selection = if self.selection_manual.is_empty() { from_editor } else { self.selection_manual.clone() };
    }

    /// Node shown by the parameters panel: the pinned node, else the last selected.
    fn panel_node(&self) -> Option<NodeId> {
        let g = self.project.history.graph();
        self.fixed.filter(|f| g.node(*f).is_some()).or_else(|| self.selection.last().copied().filter(|n| g.node(*n).is_some()))
    }

    fn viewer(&mut self, ui: &mut egui::Ui) {
        // Mapping mode on the viewer: it shows the output being aligned, with its handles.
        let mapped = self
            .mapping
            .active_output()
            .filter(|o| mapping_allowed(self.performance.active) && self.mapping.shows_on(*o, crate::mapping::Surface::Viewer));
        let shown = mapped.or_else(|| self.selection.last().copied());
        let g = self.project.history.graph();
        // What the header says of the shown node. Its name only when the parameters panel shows
        // another node (otherwise the panel already names it), the size of its image, and the
        // states that a still image would hide: frozen by the preview mode, output window closed.
        let (l, h) = shown.and_then(|n| self.engine.size(n)).unwrap_or(self.engine.resolution());
        let other = shown.filter(|n| self.panel_node() != Some(*n));
        let name = other.and_then(|n| g.node(n)).map(|x| x.name.clone());
        let texture = shown.and_then(|n| self.previews.id(n));
        let frozen = shown.is_some_and(|n| crate::preview_modes::viewer_frozen(self.settings.mode, n, &self.nodes_output(), &self.pinned));
        let closed = shown.is_some_and(|n| g.node(n).is_some_and(|x| x.kind == "output.screen") && !self.outputs.get(&n).is_some_and(|f| f.open));
        ui.horizontal(|ui| {
            ui.set_min_height(theme::CONTROL_HEIGHT);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.viewer_mapping_button(ui);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if let Some(name) = name {
                        ui.add(egui::Label::new(RichText::new(name).strong()).truncate());
                    }
                    if shown.is_some() && texture.is_some() {
                        let size = projekt_i18n::t!("panel.viewer.size", width = l, height = h);
                        ui.add(egui::Label::new(RichText::new(size).size(theme::TEXT_SMALL).color(theme::TEXT_SOFT)).truncate())
                            .on_hover_text(projekt_i18n::t!("panel.viewer.size_tooltip"));
                    }
                    if frozen {
                        theme::state_tag(ui, &projekt_i18n::t!("panel.viewer.frozen"), theme::WARNING, &projekt_i18n::t!("panel.viewer.frozen_tooltip"));
                    }
                    if closed {
                        theme::state_tag(ui, &projekt_i18n::t!("panel.viewer.output_closed"), theme::TEXT_SOFT, &projekt_i18n::t!("panel.viewer.output_closed_tooltip"));
                    }
                });
            });
        });
        let Some(n) = shown else {
            ui.centered_and_justified(|ui| ui.label(RichText::new(projekt_i18n::t!("panel.viewer.select_node")).color(theme::TEXT_SOFT)));
            return;
        };
        if mapped.is_some() {
            let out = self.mapping.viewer_bar(ui, &mut self.project.history);
            self.mapping_outcome(out);
        }
        // The error of the node, when the parameters panel (which shows it) is on another node.
        if other.is_some()
            && let Some(e) = self.engine.error(n)
        {
            ui.add(egui::Label::new(RichText::new(e).color(theme::ERROR_TEXT)).wrap());
        }
        // The image at its aspect ratio, inset in neutral bands: the mapping handles on its edges stay whole.
        let area = ui.available_rect_before_wrap();
        let image = theme::paint_image_fit(ui.painter(), area, theme::VIEWER_INSET, l as f32 / h as f32, texture, &projekt_i18n::t!("panel.viewer.no_texture"));
        // Same handles and controls as on the output window, over the image (letterbox excluded).
        // The keys belong to the mode only while no widget has the keyboard.
        if mapped.is_some() {
            let keys = self.mapping.viewer_keys(ui.ctx());
            let keyboard = keys && !self.code_windows.typing() && !self.framing.captures_keyboard();
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(area));
            let out = self.mapping.show(ui, area, image, (l, h), &mut self.project.history, keyboard);
            let quit = out.quit;
            self.mapping_outcome(out);
            if quit {
                self.mapping.stop();
            }
        }
    }

    /// Errors of the mapping mode, and the node its warning asks to select.
    fn mapping_outcome(&mut self, out: crate::mapping::Outcome) {
        for e in out.errors {
            self.report(e);
        }
        if let Some(n) = out.select {
            self.go_at_node(n);
        }
    }

    /// The viewer's button: puts the mapping handles on the viewer image, or leaves the mode.
    fn viewer_mapping_button(&mut self, ui: &mut egui::Ui) {
        let on = self.mapping.active_output().is_some_and(|o| self.mapping.shows_on(o, crate::mapping::Surface::Viewer));
        let enabled = mapping_allowed(self.performance.active) && (on || !self.nodes_output().is_empty());
        let clicked = ui
            .add_enabled(enabled, egui::Button::selectable(on, projekt_i18n::t!("mapping.button")))
            .on_hover_text(projekt_i18n::t!("mapping.button_tooltip"))
            .clicked();
        if clicked {
            self.toggle_mapping_viewer();
        }
    }

    /// Button of the parameters panel of an alignment node: opens the viewer in mapping mode with
    /// the handles of `n`, or leaves the mode when they are already there. Disabled, with the
    /// reason on hover, while no screen output is downstream of the node.
    fn mapping_node_button(&mut self, ui: &mut egui::Ui, n: NodeId, kind: &str) {
        if !crate::mapping::KINDS.contains(&kind) {
            return;
        }
        let output = crate::mapping::output_of(self.project.history.graph(), n, &self.outputs_by_priority());
        let on = output.is_some_and(|o| self.mapping.shows_on(o, crate::mapping::Surface::Viewer)) && self.mapping.target() == Some(n);
        let label = format!("{} {}", egui_phosphor::regular::CURSOR_CLICK, projekt_i18n::t!("mapping.node_button"));
        let clicked = ui
            .add_enabled(output.is_some() && mapping_allowed(self.performance.active), egui::Button::selectable(on, label).frame_when_inactive(true))
            .on_hover_text(projekt_i18n::t!("mapping.node_button_tooltip"))
            .on_disabled_hover_text(projekt_i18n::t!("mapping.node_button_no_output"))
            .clicked();
        ui.add_space(theme::SPACE_XS);
        let Some(output) = output.filter(|_| clicked) else { return };
        if on {
            self.mapping.stop();
        } else {
            self.mapping.start(self.project.history.graph(), output, &[n], crate::mapping::Surface::Viewer);
            self.tab = Tab::Viewer;
        }
    }

    fn panel_params(&mut self, ui: &mut egui::Ui) {
        self.rect_source_audio = None;
        binding::begin_rows(ui.ctx());
        ui.heading(projekt_i18n::t!("panel.params.title"));
        ui.add_space(theme::SPACE_XS);
        if self.fixed.is_some_and(|f| self.project.history.graph().node(f).is_none()) {
            self.fixed = None;
        }
        if self.fixed.is_none() {
            let several = self.nodes_selected();
            if several.len() > 1 {
                self.panel_multiple(ui, &several);
                return;
            }
        }
        let Some(n) = self.panel_node() else {
            ui.add(egui::Label::new(egui::RichText::new(projekt_i18n::t!("panel.params.no_selection")).color(theme::TEXT_SOFT)).wrap());
            return;
        };
        let Some(node) = self.project.history.graph().node(n).cloned() else { return };
        let Some(def) = registry().get(&node.kind) else { return };
        if node.kind == "audio.analysis" && self.devices_maj.is_none_or(|t| t.elapsed() >= Duration::from_secs(5)) {
            self.audio_devices = projekt_audio::devices_by_kind();
            self.devices_maj = Some(Instant::now());
        }
        self.param_header(ui, n, &node, def);
        crate::framing::open_button(ui, &mut self.framing, &node.kind, n);
        self.mapping_node_button(ui, n, &node.kind);
        if node.kind == projekt_graph::component::KIND_COMPONENT {
            self.panel_component(ui, n);
            return;
        }
        if let Some(e) = self.engine.error(n) {
            diagnostic(ui, &projekt_i18n::t!("panel.params.error"), e, theme::ERROR, theme::ERROR_TEXT);
            // Only for a model that is not installed: the button is under the error, above the settings.
            if node.kind == "texture.depth_estimate" && crate::depth_window::is_missing_error(e) {
                let label = format!("{} {}", egui_phosphor::regular::DOWNLOAD_SIMPLE, projekt_i18n::t!("node.texture.depth_estimate.install.button"));
                if ui.button(label).clicked() {
                    self.depth_window.show_install();
                }
                ui.add_space(theme::PARAM_ROW_GAP);
            }
        }
        if let Some(i) = self.engine.info(n) {
            ui.add(egui::Label::new(egui::RichText::new(i).color(theme::TEXT_SOFT)).wrap());
        }
        // The errors of the expressions are under their setting.
        if let Some(a) = self.engine.warning(n).and_then(|a| expression_field::other_warnings(a, &node, &self.engine)) {
            diagnostic(ui, &projekt_i18n::t!("panel.params.warning"), &a, theme::WARNING, theme::WARNING);
        }
        let mut errors: Vec<String> = Vec::new();
        let mut output_actions: Vec<Act> = Vec::new();
        let mut exposures: Vec<Command> = Vec::new();
        let mut browse: Option<(String, PathKind)> = None;
        // Exposable parameters: those of a computed node contained in a component.
        let parent = node.parent.filter(|_| !def.structural);
        let exposes: BTreeMap<String, String> = parent
            .and_then(|c| self.project.history.graph().node(c))
            .map(|c| c.exposed.iter().filter(|(_, e)| e.node == n).map(|(name, e)| (e.param.clone(), name.clone())).collect())
            .unwrap_or_default();
        // The action column: what drives the setting (channel, expression) when the node has a
        // setting that can be driven, and the exposure when it sits in a component. Every setting
        // reserves it, so that the value column lines up.
        let offers = |p: &ParamDef| binding::is_bindable(p) || offers_expression(def, p) || binding::has_expression(&node, &p.id);
        let link_column = def.params.iter().any(|p| !p.hidden && offers(p));
        let count = usize::from(link_column) + usize::from(parent.is_some());
        let sources = self.expressions.concerns(n).then(|| expression_field::sources(self.project.history.graph(), &self.engine, n)).unwrap_or_default();
        // The surfaces are listed in the pixels of the screen output they lead to.
        let surfaces_size = (node.kind == "texture.surfaces").then(|| {
            let output = crate::mapping::output_of(self.project.history.graph(), n, &self.outputs_by_priority());
            output.and_then(|o| self.engine.size(o)).or_else(|| self.engine.size(n)).unwrap_or(self.engine.resolution())
        });
        theme::scroll_list(ui, ("params", n.0), |ui| {
            if let Some(size) = surfaces_size {
                let mut env = crate::surfaces_panel::Env {
                    history: &mut self.project.history,
                    mapping: &mut self.mapping,
                    engine: &self.engine,
                    previews: &self.previews,
                    size,
                    gesture: self.gesture,
                };
                errors.extend(self.surfaces_panel.show(ui, &mut env, n));
            }
            let fixed = node.params.get(resolution::PARAM_RESOLUTION).cloned().unwrap_or(ParamValue::Int(0))
                == ParamValue::Int(resolution::ResolutionMode::Fixed as i32);
            for group in GROUPS {
                let params: Vec<&ParamDef> = def
                    .params
                    .iter()
                    .filter(|p| !p.hidden && group_of(&node.kind, p) == group)
                    // Width and height are only used with a fixed resolution.
                    .filter(|p| fixed || (p.id != resolution::PARAM_WIDTH && p.id != resolution::PARAM_HEIGHT))
                    .collect();
                if params.is_empty() {
                    continue;
                }
                theme::section(ui, ui.make_persistent_id(("group", n.0, group)), &group_title(group), group != "resolution" || params.iter().any(|p| binding::has_expression(&node, &p.id)), |ui| {
                for p in params {
                    if p.id == resolution::PARAM_RESOLUTION
                        && let Some((l, h)) = self.engine.size(n)
                    {
                        ui.label(egui::RichText::new(projekt_i18n::t!("panel.params.texture_size", width = l, height = h)).color(theme::TEXT_SOFT));
                    }
                    let row_top = ui.cursor().min.y;
                    let current = node.params.get(&p.id).cloned().unwrap_or_else(|| p.default.clone());
                    let file = crate::audio_diagnostics::mode_file(node.params.get("source"));
                    let link = crate::audio_diagnostics::mode_link(node.params.get("source"));
                    if node.kind == "audio.analysis" {
                        // The source is set in the "Audio source" list (device parameter).
                        if p.id == "source" {
                            continue;
                        }
                        // File mode settings are only shown in File mode.
                        if !file && matches!(p.id.as_str(), "file" | "playing" | "loop" | "muted") {
                            continue;
                        }
                        // The slot is only used by the Ableton source.
                        if !link && p.id == "slot" {
                            continue;
                        }
                    }
                    // Code nodes: their code is edited in a code window (the same button as the node header).
                    if let Some(language) = code_window::language_of(&node.kind).filter(|_| p.id == "code") {
                        self.editor_code(ui, n, language);
                        continue;
                    }
                    if node.kind == "output.screen" && p.id == "screen" && !binding::has_expression(&node, &p.id) {
                        label_param(ui, &p.label, false, ui.available_width());
                        let screens = &self.screens;
                        let screen = self.screen_of(n);
                        let chosen = ui
                            .scope(|ui| {
                                // The list spans the control width, like the other lists.
                                ui.spacing_mut().combo_width = ui.available_width() - theme::param_actions_width(count);
                                choice_screen(ui, ("screen-panel", n.0), screens, screen)
                            })
                            .inner;
                        if let Some(i) = chosen {
                            output_actions.push(Act::ChooseScreen(n, i));
                        }
                        let f = self.outputs.get(&n).copied().unwrap_or_default();
                        let mut open = f.open;
                        if ui.checkbox(&mut open, projekt_i18n::t!("panel.params.output_window")).changed() {
                            output_actions.push(Act::ToggleOutput(n));
                        }
                        let mut full = f.fullscreen;
                        if ui.checkbox(&mut full, projekt_i18n::t!("panel.params.fullscreen")).changed() {
                            output_actions.push(Act::FullscreenOutput(n));
                        }
                        ui.add_space(theme::PARAM_ROW_GAP);
                        continue;
                    }
                    if node.kind == "texture.feedback" && p.id == "target" && !binding::has_expression(&node, &p.id) {
                        let list: Vec<(NodeId, String)> = self
                            .project
                            .history
                            .graph()
                            .nodes()
                            .filter(|x| x.id != n && !registry().get(&x.kind).is_some_and(|d| d.structural))
                            .map(|x| (x.id, self.project.history.graph().path(x.id).unwrap_or_else(|| x.name.clone())))
                            .collect();
                        if let Some(new) = picker_node(ui, p, &current, &list, &projekt_i18n::t!("param.input.default"), count)
                            && let Err(e) = sync::set(&mut self.project.history, n, &p.id, new, self.gesture)
                        {
                            errors.push(e);
                        }
                        continue;
                    }
                    // Replicator template: a component of the same level.
                    if node.kind == projekt_graph::replicator::KIND_REPLICATOR && p.id == projekt_graph::replicator::PARAM_TEMPLATE {
                        let g = self.project.history.graph();
                        let list: Vec<(NodeId, String)> =
                            g.replicator_candidates(n).into_iter().filter_map(|c| g.node(c).map(|x| (c, x.name.clone()))).collect();
                        let none = projekt_i18n::t!("node.component.replicator.template.none");
                        if list.is_empty() {
                            ui.weak(projekt_i18n::t!("node.component.replicator.template.missing"));
                        }
                        if let Some(new) = picker_node(ui, p, &current, &list, &none, count)
                            && let Err(e) = sync::set(&mut self.project.history, n, &p.id, new, self.gesture)
                        {
                            errors.push(e);
                        }
                        ui.add(egui::Label::new(egui::RichText::new(projekt_i18n::t!("node.component.replicator.template.hint")).small().color(theme::TEXT_SOFT)).wrap());
                        ui.add_space(theme::PARAM_ROW_GAP);
                        continue;
                    }
                    let bound = binding::is_driven(&node, &p.id);
                    let status_lines = binding::status_lines(self.project.history.graph(), n, p);
                    let waiting = binding::waiting(&self.midi_learn, &node, n, p);
                    let mut status = |ui: &mut egui::Ui| binding::draw_status(ui, &status_lines, waiting);
                    let bindable = binding::is_bindable(p);
                    let offered = offers(p);
                    let expressible = expression_field::accepts(def, p);
                    let mut typing = ExpressionTyping::new(self.project.history.graph(), &self.engine, &self.expressions, n, p, &current);
                    let mut edit = None;
                    let exposed = exposes.get(&p.id).cloned();
                    let audio_source = node.kind == "audio.analysis" && p.id == "device";
                    let ableton = if audio_source {
                        crate::audio_diagnostics::ableton_slots(self.engine.ableton(), self.main().history.graph().ableton())
                    } else {
                        Vec::new()
                    };
                    let (history, engine, learn, gesture) = (&mut self.project.history, &self.engine, &mut self.midi_learn, self.gesture);
                    let mut draw_actions = |ui: &mut egui::Ui| {
                        if link_column {
                            if offered {
                                let done = binding::action(ui, history, engine, n, p, expressible, gesture, learn);
                                errors.extend(done.error);
                                edit = done.edit.or(edit.take());
                            } else {
                                theme::param_action_slot(ui);
                            }
                        }
                        if let Some(c) = parent {
                            match &exposed {
                                Some(name) => {
                                    let tip = projekt_i18n::t!("panel.params.exposed.hide_tooltip", name = name);
                                    if theme::param_action(ui, egui_phosphor::regular::ARROW_SQUARE_OUT, true, theme::ACCENT, &tip).clicked() {
                                        exposures.push(Command::HideParam { component: c, name: name.clone() });
                                    }
                                }
                                None => {
                                    let tip = projekt_i18n::t!("panel.params.exposed.expose");
                                    if theme::param_action(ui, egui_phosphor::regular::ARROW_SQUARE_OUT, false, theme::ACCENT, &tip).clicked() {
                                        let name = format!("{} {}", node.name, p.label);
                                        exposures.push(Command::ExposeParam { component: c, node: n, param: p.id.clone(), name: Some(name) });
                                    }
                                }
                            }
                        }
                    };
                    let mut actions = Actions { count, draw: &mut draw_actions };
                    let new = if let Some(whole) = typing.whole.clone() {
                        ui.push_id((n.0, &p.id), |ui| typing.whole_row(ui, &mut self.expressions, p, &whole, &sources, &mut actions, &mut status));
                        None
                    } else if audio_source {
                        let current = match &current {
                            ParamValue::Text(t) => t.clone(),
                            _ => String::new(),
                        };
                        label_param(ui, &projekt_i18n::t!("panel.params.audio.analyzed_sound"), false, ui.available_width());
                        let slot = match node.params.get("slot") {
                            Some(ParamValue::Int(v)) => (*v).clamp(1, SLOTS as i32) as u8,
                            _ => 1,
                        };
                        let mode = SourceMode { file, link: link.then_some(slot) };
                        let devices = &self.audio_devices;
                        let (choice, rect) = control_line(ui, !bound, &mut actions, |ui, width| choice_source_audio(ui, n, &current, mode, devices, &ableton, width));
                        self.rect_source_audio = self.gui_test.is_some().then_some(rect);
                        ui.add(egui::Label::new(egui::RichText::new(help_source_audio()).small().color(theme::TEXT_SOFT)).wrap());
                        if !file && let Some(level) = self.engine.channels(n).iter().find(|(c, _)| c == "level").map(|(_, v)| *v) {
                            crate::audio_diagnostics::level_meter(ui, ui.available_width(), level, theme::SPACE_M);
                            if self.silences.alert(n, Instant::now()) {
                                let detected = crate::audio_diagnostics::ableton_detected(self.engine.ableton());
                                let message = crate::audio_diagnostics::message_alert(&current, detected);
                                diagnostic(ui, &projekt_i18n::t!("panel.params.audio.no_sound"), &message, theme::WARNING, theme::WARNING);
                            }
                        }
                        ui.add_space(theme::PARAM_ROW_GAP);
                        let mut set_source = |history: &mut _, source: i32| {
                            if let Err(e) = sync::set(history, n, "source", ParamValue::Int(source), self.gesture) {
                                errors.push(e);
                            }
                        };
                        match choice {
                            None => None,
                            Some(ChoiceAudio::File) => {
                                if !file {
                                    set_source(&mut self.project.history, crate::audio_diagnostics::SOURCE_FILE);
                                }
                                None
                            }
                            Some(ChoiceAudio::Link(chosen)) => {
                                if !link {
                                    set_source(&mut self.project.history, crate::audio_diagnostics::SOURCE_LINK);
                                }
                                if chosen != slot && let Err(e) = sync::set(&mut self.project.history, n, "slot", ParamValue::Int(chosen as i32), self.gesture) {
                                    errors.push(e);
                                }
                                None
                            }
                            Some(ChoiceAudio::Device(name)) => {
                                if file || link {
                                    set_source(&mut self.project.history, crate::audio_diagnostics::SOURCE_DEVICE);
                                }
                                (name != current).then_some(ParamValue::Text(name))
                            }
                        }
                    } else if crate::export_window::has_button(&node.kind, &p.id) {
                        control_line(ui, true, &mut actions, |ui, _| crate::export_window::record_button(ui, &current, !bound))
                    } else if crate::share_input::has_list(&node.kind, &p.id) {
                        label_param(ui, &p.label, bound, ui.available_width());
                        let chosen = control_line(ui, true, &mut actions, |ui, width| crate::share_input::list_widget(ui, n, &node.kind, &current, !bound, width));
                        let typed = field_line(ui, &actions, |ui, width| crate::share_input::field_widget(ui, &current, !bound, width));
                        ui.add_space(theme::PARAM_ROW_GAP);
                        chosen.or(typed)
                    } else if crate::camera_input::has_list(&node.kind, &p.id) {
                        let device = match node.params.get("device") {
                            Some(ParamValue::Text(t)) => t.clone(),
                            _ => String::new(),
                        };
                        label_param(ui, &p.label, bound, ui.available_width());
                        let chosen = control_line(ui, true, &mut actions, |ui, width| crate::camera_input::list_widget(ui, n, p, &current, &device, !bound, width));
                        let typed = if crate::camera_input::has_field(p) {
                            field_line(ui, &actions, |ui, width| crate::camera_input::field_widget(ui, &current, !bound, width))
                        } else {
                            None
                        };
                        ui.add_space(theme::PARAM_ROW_GAP);
                        chosen.or(typed)
                    } else {
                        let mut request = false;
                        // Its own ids: the text being typed in a field never moves to another node.
                        let shown = typing.shown(p, &current).clone();
                        let mut row = Row { enabled: !bound || typing.partial(p), actions: &mut actions, status: &mut status, browse: &mut request, typing: Some((&mut typing, &mut self.expressions, &sources)) };
                        let r = ui.push_id((n.0, &p.id), |ui| widget_param(ui, p, &shown, &mut row)).inner;
                        if request && let Some(kind) = &p.path {
                            browse = Some((p.id.clone(), kind.clone()));
                        }
                        r
                    };
                    if let Some((key, text)) = edit {
                        self.expressions.open(ui.ctx(), n, &key, text, false);
                    }
                    typing.finish(ui.ctx(), &mut self.expressions, &mut self.project.history, n, p, expressible);
                    if let Some(mut new) = new {
                        relativize_value(p, &mut new, self.engine.project_folder());
                        if let Err(e) = sync::set_param(&mut self.project.history, n, &p.id, new, self.gesture) {
                            errors.push(e);
                        }
                    }
                    if node.kind == "texture.subtitles" && p.id == "file" {
                        let label = format!("{} {}", egui_phosphor::regular::SUBTITLES, projekt_i18n::t!("subtitles.editor.open"));
                        if ui.button(label).on_hover_text(projekt_i18n::t!("subtitles.editor.open_tooltip")).clicked() {
                            let env = self.subtitles_env(n);
                            self.subtitles.open(n, &env);
                        }
                        ui.add_space(theme::PARAM_ROW_GAP);
                    }
                    if crate::depth_window::has_button(&node.kind, &p.id)
                        && let Some(ParamValue::Text(text)) = node.params.get("file")
                    {
                        let label = format!("{} {}", egui_phosphor::regular::STACK, projekt_i18n::t!("depth.window.open"));
                        let button = ui.add_enabled(!bound && !text.trim().is_empty(), egui::Button::new(label));
                        if button.on_hover_text(projekt_i18n::t!("depth.window.open_tooltip")).clicked() {
                            let file = projekt_engine::files::resolve_path(text, self.engine.project_folder());
                            self.depth_window.show_for(crate::depth_window::Source { node: n, name: node.name.clone(), text: text.clone(), file });
                        }
                        ui.add_space(theme::PARAM_ROW_GAP);
                    }
                    let rect = Rect::from_min_max(egui::pos2(ui.max_rect().left(), row_top), egui::pos2(ui.max_rect().right(), ui.cursor().min.y));
                    // Right click on a setting: "Add to panel" (the link button has its own menu).
                    if crate::panels::values::default_option(p.type_, !p.choices.is_empty()).is_some()
                        && ui.rect_contains_pointer(rect)
                        && ui.input(|i| i.pointer.secondary_clicked())
                        && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
                    {
                        self.panels.request_add(ui.ctx(), n, p.id.clone(), pos);
                    }
                    // A Channels wire dropped on the row binds the setting (a colour: the drop
                    // asks which component, or all of them).
                    if bindable {
                        drop_row(ui, n, &p.id, rect);
                    }
                }
                });
            }
            ui.add_space(theme::SPACE_M);
        });
        if let Some((param, kind)) = browse {
            self.launch_browse(vec![n], &param, kind);
        }
        for cmd in exposures {
            if let Err(e) = apply(&mut self.project.history, cmd, None) {
                errors.push(e);
            }
        }
        for e in errors {
            self.report(e);
        }
        let ctx = ui.ctx().clone();
        for a in output_actions {
            self.run(&ctx, a);
        }
    }

    /// Header of the parameters panel: one card with the category (dot, name, node type), the
    /// pin button, the editable name, the path inside a component and the live preview switch.
    fn param_header(&mut self, ui: &mut egui::Ui, n: NodeId, node: &projekt_graph::Node, def: &projekt_graph::NodeKindDef) {
        let category = theme::category(&def.id, &def.category);
        let color = theme::color_category(category);
        theme::frame_param_header().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = theme::SPACE_S;
                let (badge, _) = ui.allocate_exact_size(vec2(theme::SPACE_M, theme::SPACE_M), egui::Sense::hover());
                ui.painter().rect_filled(badge, egui::CornerRadius::same(theme::RADIUS_SMALL / 2), color);
                ui.label(egui::RichText::new(category).strong().color(theme::TEXT));
                let pin_width = theme::PARAM_ACTION + theme::SPACE_S;
                // The node type; its identifier on hover (for the MCP and the scripts).
                // (Not repeated when it is the category itself, "Component".)
                ui.allocate_ui_with_layout(vec2((ui.available_width() - pin_width).max(0.0), theme::CONTROL_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if def.label != category {
                        ui.add(egui::Label::new(egui::RichText::new(&def.label).small().color(theme::TEXT_SOFT)).truncate()).on_hover_text(&def.id);
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let pinned = self.fixed == Some(n);
                    let glyph = if pinned { egui_phosphor::regular::PUSH_PIN_SLASH } else { egui_phosphor::regular::PUSH_PIN };
                    let help = if pinned { projekt_i18n::t!("panel.params.pin.unpin") } else { projekt_i18n::t!("panel.params.pin.tooltip") };
                    if theme::param_action(ui, glyph, pinned, theme::ACCENT, &help).clicked() {
                        self.fixed = (!pinned).then_some(n);
                    }
                });
            });
            ui.add_space(theme::SPACE_XS);
            self.field_name(ui, n, &node.name);
            if let Some(path) = self.project.history.graph().path(n).filter(|c| c.contains('/')) {
                ui.add(egui::Label::new(egui::RichText::new(projekt_i18n::t!("panel.params.node_path", path = path)).small().color(theme::TEXT_SOFT)).wrap());
            }
            if self.produces_texture(n) {
                ui.add_space(theme::SPACE_XS);
                let mut pinned = self.pinned.contains(&n);
                let help = projekt_i18n::t!("panel.params.live_preview.tooltip");
                if ui.checkbox(&mut pinned, projekt_i18n::t!("panel.params.live_preview.label")).on_hover_text(help).changed() {
                    if pinned {
                        self.pinned.insert(n);
                    } else {
                        self.pinned.remove(&n);
                    }
                }
            }
        });
        ui.add_space(theme::SPACE_S);
    }

    /// A wire dragged from a Channels output and released over a bindable row of the parameters
    /// panel binds that parameter to the source (the editor itself never sees such a drop).
    /// With several channels, a small menu at the drop point asks which one.
    fn channel_drop(&mut self, ctx: &egui::Context) {
        if let Some(drag) = view::channel_drag(ctx) {
            let (down, released, pos) = ctx.input(|i| (i.pointer.primary_down(), i.pointer.primary_released(), i.pointer.latest_pos()));
            if !down {
                view::end_channel_drag(ctx);
                if let Some(pos) = pos.filter(|_| released) {
                    let rows = binding::rows(ctx);
                    if let Some(row) = binding::row_at(&rows, pos) {
                        let channels: Vec<String> = self.engine.channels(drag.node).iter().map(|(c, _)| c.clone()).collect();
                        match binding::plan_drop(self.project.history.graph(), drag.node, &channels, row) {
                            Ok(binding::Plan::Bind(cmd)) => {
                                if let Err(e) = apply(&mut self.project.history, cmd, None) {
                                    self.report(e);
                                }
                            }
                            Ok(binding::Plan::Choose { keys, channels }) => {
                                let key = match keys.as_slice() {
                                    [(key, _)] => Some(key.clone()),
                                    _ => None,
                                };
                                let channel = key.as_ref().and(channels.first()).filter(|_| channels.len() == 1).cloned();
                                self.channel_menu = Some(ChannelMenu { node: row.node, keys, key, source: drag.node, channels, channel, pos });
                            }
                            Err(e) => self.report(e),
                        }
                    }
                }
            }
        }
        let Some(menu) = self.channel_menu.clone() else { return };
        let (mut key, mut channel) = (menu.key.clone(), menu.channel.clone());
        // An expression is never replaced without asking: once the key and the channel are known,
        // the menu shows what would be lost.
        let expression_of = |key: &Option<String>| self.project.history.graph().node(menu.node)?.expressions.get(key.as_ref()?).map(|e| e.text.clone());
        let (mut replace, mut cancel) = (false, false);
        let area = egui::Area::new(egui::Id::unique("channel-menu")).order(egui::Order::Foreground).fixed_pos(menu.pos).constrain_to(theme::work_area(ctx)).show(ctx, |ui| {
            theme::frame_popup().show(ui, |ui| {
                if key.is_none() {
                    // First the component of a colour (R, G, B, A or all of them).
                    ui.weak(projekt_i18n::t!("binding.drop.choose_component"));
                    for (k, label) in &menu.keys {
                        if ui.button(label).clicked() {
                            key = Some(k.clone());
                            if let [only] = menu.channels.as_slice() {
                                channel = Some(only.clone());
                            }
                        }
                    }
                } else if channel.is_none() {
                    ui.weak(projekt_i18n::t!("binding.drop.choose"));
                    for c in &menu.channels {
                        if ui.button(c).clicked() {
                            channel = Some(c.clone());
                        }
                    }
                } else if let Some(text) = expression_of(&key) {
                    ui.set_max_width(theme::BINDING_POPUP_WIDTH);
                    ui.label(projekt_i18n::t!("expression.replace.question"));
                    ui.add(egui::Label::new(egui::RichText::new(text).monospace().color(theme::MODULATION)).wrap());
                    ui.horizontal(|ui| {
                        cancel = ui.button(projekt_i18n::t!("dialog.cancel")).clicked();
                        replace = ui.button(projekt_i18n::t!("expression.replace.confirm")).clicked();
                    });
                }
            });
        });
        let outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p)));
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let ready = channel.is_some() && key.is_some() && (replace || expression_of(&key).is_none());
        if ready && let (Some(channel), Some(key)) = (&channel, &key) {
            let cmd = binding::bind_command(menu.node, key, menu.source, channel);
            if let Err(e) = apply(&mut self.project.history, cmd, None) {
                self.report(e);
            }
        }
        if ready || cancel || outside || escape {
            self.channel_menu = None;
        } else if let Some(m) = &mut self.channel_menu {
            (m.key, m.channel) = (key, channel);
        }
    }

    /// Follows the silence of each `audio.analysis` node on the Device source (panel and node
    /// alert), on the level captured before gain. Called every frame, after evaluation.
    fn follow_silences(&mut self, now: Instant) {
        let g = self.project.history.graph();
        let analyses: Vec<NodeId> = g.nodes().filter(|x| x.kind == "audio.analysis").map(|x| x.id).collect();
        for &n in &analyses {
            let file = crate::audio_diagnostics::mode_file(g.node(n).and_then(|x| x.params.get("source")));
            let level = if file { None } else { self.engine.captured_level(n) };
            self.silences.follow(n, level, now);
        }
        self.silences.keep(&analyses);
    }

    /// Starts the audio diagnostic in the background (the audio devices are slow to list); a
    /// request already pending is kept.
    fn request_audio_diagnostic(&mut self, ctx: &egui::Context) {
        if self.pending_audio_diagnostic.is_none() {
            let ctx = ctx.clone();
            self.pending_audio_diagnostic = Some(crate::journal::request_audio_diagnostic(move || ctx.request_repaint()));
        }
        self.report(projekt_i18n::t!("toast.audio_diagnostic.running"));
    }

    /// Copies the audio diagnostic to the clipboard once it has been built.
    fn receive_audio_diagnostic(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.pending_audio_diagnostic else { return };
        let text = match rx.try_recv() {
            Ok(text) => Some(text),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => None,
        };
        self.pending_audio_diagnostic = None;
        match text {
            Some(text) => {
                ctx.copy_text(text);
                self.report(projekt_i18n::t!("toast.audio_diagnostic.copied"));
            }
            None => self.report(projekt_i18n::t!("toast.audio_diagnostic.failed")),
        }
    }

    /// Opens the file or folder dialog (system portal) in a thread: the UI does not
    /// freeze. The result is picked up by [`Self::receive_file_chosen`].
    fn launch_browse(&mut self, nodes: Vec<NodeId>, param: &str, kind: PathKind) {
        if self.browse.is_some() {
            return;
        }
        let title = match &kind {
            PathKind::File { .. } => projekt_i18n::t!("file.dialog.choose"),
            PathKind::Folder => projekt_i18n::t!("file.dialog.choose_folder"),
        };
        let mut request = Request::new(title).directory(self.engine.project_folder().map(Path::to_path_buf));
        let pending = match kind {
            PathKind::File { extensions } => {
                if !extensions.is_empty() {
                    let extensions: Vec<&str> = extensions.iter().map(String::as_str).collect();
                    request = request.filter(projekt_i18n::t!("file.dialog.supported"), &extensions);
                }
                file_dialogs::open_file(request.filter(projekt_i18n::t!("file.dialog.all"), &["*"]))
            }
            PathKind::Folder => file_dialogs::pick_folder(request),
        };
        self.browse = Some((nodes, param.to_string(), self.session, pending));
    }

    /// Applies the path chosen in the "Browse..." dialog (relative to the project if possible),
    /// as one history entry.
    fn receive_file_chosen(&mut self) {
        let Some(outcome) = self.browse.as_ref().and_then(|(_, _, _, pending)| pending.poll()) else { return };
        let Some((nodes, param, session, _)) = self.browse.take() else { return };
        // The ids belong to a document replaced since.
        if session != self.session {
            return self.report_stale_choice(&outcome);
        }
        let path = match outcome {
            Outcome::Chosen(path) => path,
            Outcome::Cancelled => return,
            Outcome::Unavailable => return self.notify(Level::Warning, file_dialogs::unavailable_message()),
        };
        let mut text = path.to_string_lossy().into_owned();
        if let Some(d) = self.engine.project_folder() {
            text = projekt_engine::files::relativize(&text, d);
        }
        let commands = nodes.into_iter().map(|node| Command::SetParam { node, param: param.clone(), value: ParamValue::Text(text.clone()) }).collect();
        if let Err(e) = apply(&mut self.project.history, Command::Batch(commands), None) {
            self.report(e);
        }
    }

    /// Folder of the project the scene table is relative to (`None` if the project is not saved).
    fn scene_folder(&self) -> Option<PathBuf> {
        self.main().path.as_deref().and_then(Path::parent).map(Path::to_path_buf)
    }

    /// "Parcourir..." of scene `i` in the Ableton window: the explorer opens in the project folder.
    fn ask_scene(&mut self, i: usize) {
        if self.ableton_browse.is_some() {
            return;
        }
        if self.scene_folder().is_none() {
            return self.notify(Level::Warning, projekt_i18n::t!("toast.ableton.scene_save_first"));
        }
        let request = Request::new(projekt_i18n::t!("file.dialog.choose"))
            .directory(file_dialogs::default_directory(self.main().path.as_deref(), dirs::document_dir()))
            .filter(projekt_i18n::t!("file.dialog.projects"), &[PROJECT_EXTENSION]);
        self.ableton_browse = Some((i, self.session, file_dialogs::open_file(request)));
    }

    /// Puts the scene chosen in the explorer in the Ableton window, as a path relative to the
    /// project folder; outside of it, nothing changes and a notification says why. The change is
    /// only saved by "Apply", like a typed path.
    fn receive_scene_chosen(&mut self) {
        let Some(outcome) = self.ableton_browse.as_ref().and_then(|(_, _, pending)| pending.poll()) else { return };
        let Some((i, session, _)) = self.ableton_browse.take() else { return };
        // The scene table is the one of the main project, whatever the scene on screen.
        if !session.same_project(self.session) {
            return self.report_stale_choice(&outcome);
        }
        let path = match outcome {
            Outcome::Chosen(path) => path,
            Outcome::Cancelled => return,
            Outcome::Unavailable => return self.notify(Level::Warning, file_dialogs::unavailable_message()),
        };
        let Some(folder) = self.scene_folder() else {
            return self.notify(Level::Warning, projekt_i18n::t!("toast.ableton.scene_save_first"));
        };
        let Some(relative) = master::relative_scene_path(&path, &folder) else {
            return self.notify(Level::Warning, projekt_i18n::t!("toast.ableton.scene_outside", folder = folder.display()));
        };
        let base = self.main().history.graph().ableton().clone();
        let edit = self.ableton_edit.get_or_insert(base);
        edit.scenes.resize(Ableton::SCENES_MAX, String::new());
        edit.scenes[i] = relative;
    }

    /// Multiple selection: the selected nodes (a click keeps only that one), then the common
    /// parameters (same id and same type), editable together; a change applies to all the nodes.
    fn panel_multiple(&mut self, ui: &mut egui::Ui, ids: &[NodeId]) {
        ui.label(egui::RichText::new(projekt_i18n::t!("panel.params.multi.title", count = ids.len())).strong());
        let g = self.project.history.graph();
        let nodes: Vec<projekt_graph::Node> = ids.iter().filter_map(|n| g.node(*n).cloned()).collect();
        let defs: Vec<&projekt_graph::NodeKindDef> = nodes.iter().filter_map(|n| registry().get(&n.kind)).collect();
        if nodes.len() < 2 || defs.len() != nodes.len() {
            return;
        }
        let common: Vec<&ParamDef> = defs[0]
            .params
            .iter()
            .filter(|p| p.id != "code" && !p.hidden && !defs[0].structural)
            .filter(|p| {
                defs.iter().all(|d| {
                    d.param(&p.id)
                        .is_some_and(|q| std::mem::discriminant(&q.default) == std::mem::discriminant(&p.default) && q.choices == p.choices)
                })
            })
            .collect();
        let mut changes: Vec<(String, ParamValue)> = Vec::new();
        let mut browse: Option<(String, PathKind)> = None;
        let mut only: Option<NodeId> = None;
        theme::scroll_list(ui, "multiple", |ui| {
            theme::section(ui, ui.make_persistent_id("multi-common"), &projekt_i18n::t!("panel.params.multi.common"), true, |ui| {
                if common.is_empty() {
                    ui.add(egui::Label::new(egui::RichText::new(projekt_i18n::t!("panel.params.multi.none")).color(theme::TEXT_SOFT)).wrap());
                }
                for p in &common {
                    let value = |n: &projekt_graph::Node| n.params.get(&p.id).cloned().unwrap_or_else(|| p.default.clone());
                    let current = value(&nodes[0]);
                    let different = nodes.iter().any(|n| value(n) != current);
                    let bound = nodes.iter().any(|n| binding::is_driven(n, &p.id));
                    let mut notes: Vec<String> = Vec::new();
                    if bound {
                        notes.push(projekt_i18n::t!("panel.params.multi.bound"));
                    }
                    if different {
                        notes.push(projekt_i18n::t!("panel.params.multi.differs"));
                    }
                    let mut status = |ui: &mut egui::Ui| {
                        for note in &notes {
                            ui.add(egui::Label::new(egui::RichText::new(note).small().color(theme::TEXT_SOFT)).wrap());
                        }
                    };
                    let mut request = false;
                    let mut actions = Actions { count: 0, draw: &mut no_action };
                    let mut row = Row { enabled: !bound, actions: &mut actions, status: &mut status, browse: &mut request, typing: None };
                    let new = ui.push_id((ids, &p.id), |ui| widget_param(ui, p, &current, &mut row)).inner;
                    // The dialog offers what the first node accepts.
                    if request && let Some(kind) = &p.path {
                        browse = Some((p.id.clone(), kind.clone()));
                    }
                    if let Some(mut v) = new {
                        relativize_value(p, &mut v, self.engine.project_folder());
                        changes.push((p.id.clone(), v));
                    }
                }
            });
            theme::section(ui, ui.make_persistent_id("multi-nodes"), &projekt_i18n::t!("panel.params.multi.nodes"), true, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for node in &nodes {
                    let color = registry().get(&node.kind).map_or(theme::TEXT_SOFT, |d| theme::color_category(theme::category(&d.id, &d.category)));
                    let (r, rect) = theme::list_row(ui, false, egui::Sense::click());
                    ui.painter().circle_filled(egui::pos2(rect.left() + theme::SPACE_M, rect.center().y), theme::LIST_DOT / 2.0, color);
                    theme::list_text(ui, rect, rect.left() + theme::SPACE_XL + theme::SPACE_XS, &node.name, theme::TEXT);
                    if r.on_hover_text(projekt_i18n::t!("panel.params.multi.only")).clicked() {
                        only = Some(node.id);
                    }
                }
            });
            ui.add_space(theme::SPACE_M);
        });
        let mut errors = Vec::new();
        for (param, v) in changes {
            for n in ids {
                if let Err(e) = sync::set(&mut self.project.history, *n, &param, v.clone(), self.gesture) {
                    errors.push(e);
                }
            }
        }
        for e in errors {
            self.report(e);
        }
        if let Some((param, kind)) = browse {
            self.launch_browse(ids.to_vec(), &param, kind);
        }
        if let Some(n) = only {
            self.selection_manual = vec![n];
            self.selection = vec![n];
        }
    }

    /// Node name, editable (renamed on focus loss, one history entry).
    fn field_name(&mut self, ui: &mut egui::Ui, n: NodeId, current: &str) {
        let mut text = match &self.renaming {
            Some((id, t)) if *id == n => t.clone(),
            _ => current.to_string(),
        };
        let r = ui.add(egui::TextEdit::singleline(&mut text).margin(theme::FIELD_MARGIN).font(egui::TextStyle::Heading).desired_width(f32::INFINITY));
        if r.changed() {
            self.renaming = Some((n, text.clone()));
        }
        if r.lost_focus()
            && let Some((id, t)) = self.renaming.take()
            && id == n
            && t != current
            && let Err(e) = apply(&mut self.project.history, Command::RenameNode { node: n, name: t }, None)
        {
            self.report(e);
        }
    }

    /// Component panel: actions, exposed parameters (edited in their nodes), ports.
    fn panel_component(&mut self, ui: &mut egui::Ui, c: NodeId) {
        let mut actions = vec![];
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(theme::SPACE_XS, theme::SPACE_XS);
            if ui.button(projekt_i18n::t!("panel.component.enter")).clicked() {
                actions.push(Act::Level(Some(c)));
            }
            if ui.button(projekt_i18n::t!("panel.component.ungroup")).clicked() {
                actions.push(Act::Ungroup);
            }
            if ui.button(projekt_i18n::t!("panel.component.save_to_library")).clicked() {
                actions.push(Act::SaveComponent(c));
            }
            if ui.button(projekt_i18n::t!("panel.component.export")).clicked() {
                actions.push(Act::ExportComponent(c));
            }
        });
        let exposes = self.project.history.graph().exposed_params(c);
        let mut errors = vec![];
        let mut hide = vec![];
        let mut browse: Option<(NodeId, String, PathKind)> = None;
        theme::scroll_list(ui, ("component", c.0), |ui| {
            theme::section(ui, ui.make_persistent_id(("exposed", c.0)), &projekt_i18n::t!("panel.component.exposed.label"), true, |ui| {
                if exposes.is_empty() {
                    ui.add(egui::Label::new(egui::RichText::new(projekt_i18n::t!("panel.component.exposed.none")).color(theme::TEXT_SOFT)).wrap());
                }
                for (name, node, pd) in &exposes {
                    let Some(inner_node) = self.project.history.graph().node(*node) else { continue };
                    let current = inner_node.params.get(&pd.id).cloned().unwrap_or_else(|| pd.default.clone());
                    let bound = binding::is_driven(inner_node, &pd.id);
                    let expressible = registry().get(&inner_node.kind).is_some_and(|def| expression_field::accepts(def, pd));
                    let graph = self.project.history.graph();
                    let mut typing = ExpressionTyping::new(graph, &self.engine, &self.expressions, *node, pd, &current);
                    let sources = if self.expressions.concerns(*node) { expression_field::sources(graph, &self.engine, *node) } else { Vec::new() };
                    let lines = binding::status_lines(self.project.history.graph(), *node, pd);
                    let mut status = |ui: &mut egui::Ui| binding::draw_status(ui, &lines, false);
                    let mut displayed = pd.clone();
                    displayed.label = name.clone();
                    let mut hide_this = false;
                    let mut draw = |ui: &mut egui::Ui| {
                        let tip = projekt_i18n::t!("panel.component.hide");
                        hide_this |= theme::param_action(ui, egui_phosphor::regular::EYE_SLASH, false, theme::ACCENT, &tip).clicked();
                    };
                    let mut row_actions = Actions { count: 1, draw: &mut draw };
                    let mut request = false;
                    let new = ui
                        .push_id((node.0, &pd.id), |ui| {
                            if let Some(whole) = typing.whole.clone() {
                                typing.whole_row(ui, &mut self.expressions, &displayed, &whole, &sources, &mut row_actions, &mut status);
                                return None;
                            }
                            let shown = typing.shown(pd, &current).clone();
                            let mut row = Row {
                                enabled: !bound || typing.partial(pd),
                                actions: &mut row_actions,
                                status: &mut status,
                                browse: &mut request,
                                typing: Some((&mut typing, &mut self.expressions, &sources)),
                            };
                            widget_param(ui, &displayed, &shown, &mut row)
                        })
                        .inner;
                    typing.finish(ui.ctx(), &mut self.expressions, &mut self.project.history, *node, pd, expressible);
                    if let Some(mut v) = new {
                        relativize_value(pd, &mut v, self.engine.project_folder());
                        if let Err(e) = sync::set(&mut self.project.history, *node, &pd.id, v, self.gesture) {
                            errors.push(e);
                        }
                    }
                    if request && let Some(kind) = &pd.path {
                        browse = Some((*node, pd.id.clone(), kind.clone()));
                    }
                    if hide_this {
                        hide.push(name.clone());
                    }
                }
            });
            let g = self.project.history.graph();
            let ports = |v: Vec<projekt_graph::PortDef>| {
                if v.is_empty() {
                    projekt_i18n::t!("panel.component.no_port")
                } else {
                    v.iter().map(|p| format!("{} ({})", p.name, theme::name_type(p.type_))).collect::<Vec<_>>().join(", ")
                }
            };
            let (inputs, outputs) = (ports(g.inputs_of(c)), ports(g.outputs_of(c)));
            theme::section(ui, ui.make_persistent_id(("ports", c.0)), &projekt_i18n::t!("panel.component.ports"), true, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(projekt_i18n::t!("panel.component.inputs", ports = inputs)).color(theme::TEXT_SOFT)).wrap());
                ui.add(egui::Label::new(egui::RichText::new(projekt_i18n::t!("panel.component.outputs", ports = outputs)).color(theme::TEXT_SOFT)).wrap());
            });
            ui.add_space(theme::SPACE_M);
        });
        if let Some((node, param, kind)) = browse {
            self.launch_browse(vec![node], &param, kind);
        }
        for name in hide {
            if let Err(e) = apply(&mut self.project.history, Command::HideParam { component: c, name }, None) {
                errors.push(e);
            }
        }
        for e in errors {
            self.report(e);
        }
        let ctx = ui.ctx().clone();
        for a in actions {
            if matches!(a, Act::Ungroup) {
                self.selection = vec![c];
                self.selection_manual = vec![c];
            }
            self.run(&ctx, a);
        }
    }

    /// What the subtitles editor of node `n` needs: its file, its clock and its tempo.
    fn subtitles_env(&self, n: NodeId) -> crate::subtitles_editor::Env {
        use projekt_graph::ParamValue;
        let g = self.project.history.graph();
        let Some(node) = g.node(n) else { return Default::default() };
        let float = |id: &str, default: f64| match node.params.get(id) {
            Some(ParamValue::Float(v)) => f64::from(*v),
            _ => default,
        };
        let int = |id: &str| match node.params.get(id) {
            Some(ParamValue::Int(v)) => *v,
            _ => 0,
        };
        let file = match node.params.get("file") {
            Some(ParamValue::Text(t)) => t.clone(),
            _ => String::new(),
        };
        let source = int("source");
        let transport = source == 1;
        let param_tempo = float("tempo", 120.0);
        let (tempo, per_bar) = match (source, self.engine.ableton()) {
            (1, Some(a)) => {
                let t = a.transport();
                (Some(if t.bpm >= 1.0 { f64::from(t.bpm) } else { param_tempo }), t.num.max(1) as u32)
            }
            (1, None) => (Some(param_tempo), 4),
            (2, _) if int("unit") == 1 => (Some(param_tempo), 4),
            _ => (None, 4),
        };
        // `time` channel of the node: the position it read in the file on the last frame.
        let playhead = self.engine.channels(n).iter().find(|(k, _)| k == "time").map(|(_, v)| f64::from(*v));
        crate::subtitles_editor::Env {
            name: node.name.clone(),
            file,
            folder: self.engine.project_folder().map(std::path::Path::to_path_buf),
            max_duration: float("max_duration", 5.0),
            playhead,
            tempo,
            beats_per_bar: per_bar,
            offset: float("offset", 0.0),
            transport,
        }
    }

    /// Shows the subtitles editors; closes those whose node is gone.
    fn show_subtitles(&mut self, ctx: &egui::Context) {
        for n in self.subtitles.ids() {
            if self.project.history.graph().node(n).is_none() {
                if let Some(note) = self.subtitles.close_lost(n) {
                    self.report(note);
                }
                continue;
            }
            let env = self.subtitles_env(n);
            for note in self.subtitles.show(ctx, n, &env) {
                self.report(note);
            }
        }
    }

    /// Side panel of a code node: the button opening its code window, and the compile status.
    fn editor_code(&mut self, ui: &mut egui::Ui, n: NodeId, language: code_editor::Language) {
        ui.weak(code_window::language_hint(language));
        let label = format!("{} {}", egui_phosphor::regular::CODE, projekt_i18n::t!("panel.code.open"));
        if ui.button(label).on_hover_text(projekt_i18n::t!("panel.code.header_tooltip")).clicked() {
            self.code_windows.open(ui.ctx(), &self.project.history, n);
        }
        match self.engine.error(n) {
            Some(_) => {
                ui.colored_label(theme::ERROR_TEXT, code_window::error_status(language));
            }
            None => {
                ui.colored_label(theme::OK, projekt_i18n::t!("panel.code.compiled"));
            }
        }
    }

    fn window_dialog(&mut self, ctx: &egui::Context) {
        let mut validate = false;
        let mut undo = false;
        let mut browse = false;
        if let Some(d) = &mut self.dialog {
            let title = if d.open { projekt_i18n::t!("dialog.project.open_title") } else { projekt_i18n::t!("dialog.project.save_title") };
            // The path field keeps the focus: Escape in it cancels, like the cross.
            let escape = ctx.input(|i| i.key_pressed(Key::Escape));
            let shown = theme::Floating::dialog("project-path", title).width(theme::WINDOW_WIDTH).show(ctx, |ui| {
                ui.label(projekt_i18n::t!("dialog.project.path_hint"));
                let field = theme::path_field(ui, &mut d.path, file_dialogs::known_available().then_some(&mut browse));
                field.response.request_focus();
                validate |= field.submitted;
                theme::window_actions(ui, |ui| {
                    validate |= theme::button_primary(ui, true, &if d.open { projekt_i18n::t!("dialog.project.open") } else { projekt_i18n::t!("dialog.project.save") }).clicked();
                    undo |= ui.button(projekt_i18n::t!("dialog.cancel")).clicked();
                });
            });
            undo |= shown.closed || escape;
        }
        if browse {
            if let Some((path, open)) = self.dialog.as_ref().map(|d| (d.path.clone(), d.open)) {
                self.browse_field(FileChoice::ProjectField, &path, !open);
            }
        } else if validate {
            self.validate_dialog();
        } else if undo && let Some(r) = self.dialog.take().and_then(|d| d.then) {
            self.report_save_cancelled(&r);
        }
    }

    /// Adds a note or a frame whose top left corner is `top_left` (graph frame), in the displayed level.
    fn add_comment(&mut self, kind: CommentKind, top_left: Pos2) {
        let mut comment = projekt_graph::Comment::new(kind, [top_left.x, top_left.y], comment_size(kind));
        comment.parent = self.level();
        if let Err(e) = apply(&mut self.project.history, Command::AddComment { comment }, None) {
            self.report(e);
        }
    }

    /// Node search opened by Tab or Shift+A, at the pointer position. Below the node types, a
    /// note or a frame to add at the pointer (see `menu_extra`).
    fn search_tab(&mut self, ctx: &egui::Context) {
        let mut add: Option<(String, Pos2)> = None;
        let mut extra: Option<(CommentKind, Pos2)> = None;
        let mut close = false;
        if let Some((pos, text)) = &mut self.search_tab {
            let in_component = self.mirror.level().is_some();
            // Kept inside the work area: near the bottom or the right edge, the popup moves up or
            // left instead of running over the status bar.
            let r = egui::Area::new(egui::Id::unique("search-tab"))
                .order(egui::Order::Foreground)
                .fixed_pos(*pos)
                .constrain_to(theme::work_area(ctx))
                .show(ctx, |ui| {
                    theme::frame_popup().show(ui, |ui| {
                        // As wide as the search field: the list and the entries share its edges.
                        ui.set_max_width(theme::SEARCH_POPUP_WIDTH);
                        (menu_search(ui, text, in_component), menu_extra(ui))
                    })
                });
            let g = self.transform.inverse() * *pos;
            let (kind, picked) = r.inner.inner;
            if let Some(kind) = kind {
                add = Some((kind, g));
            }
            if let Some(e) = picked {
                extra = Some((e, g));
            }
            if ctx.input(|i| i.key_pressed(Key::Escape)) || (r.response.clicked_elsewhere()) {
                close = true;
            }
        }
        if let Some((e, g)) = extra {
            self.add_comment(e, g);
            close = true;
        }
        if let Some((kind, pos)) = add {
            // Dropped on a link: the node is inserted into it (in a single step), otherwise a plain add.
            let g = self.project.history.graph();
            let level = self.level();
            let insertion = search::link_under_point_in(g, [pos.x, pos.y], 15.0, level)
                .and_then(|l| search::command_insert_on_link(g, &kind, [pos.x, pos.y], &l));
            let done = match insertion {
                Some((cmd, _)) => apply(&mut self.project.history, cmd, None),
                None => Err(String::new()),
            };
            if done.is_err() {
                let add = g_add(self.project.history.graph(), &kind, [pos.x, pos.y], level)
                    .and_then(|cmd| apply(&mut self.project.history, cmd, None));
                if let Err(e) = add {
                    self.report(e);
                }
            }
            close = true;
        }
        if close {
            self.search_tab = None;
        }
    }

    /// Window to export or import a component (path of a *.projekt-comp file).
    fn window_component(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.component_dialog else { return };
        let (mut validate, mut undo, mut browse) = (false, false, false);
        let title = if d.exported.is_some() { projekt_i18n::t!("dialog.component.export_title") } else { projekt_i18n::t!("dialog.component.import_title") };
        let escape = ctx.input(|i| i.key_pressed(Key::Escape));
        let shown = theme::Floating::dialog("component-path", title).width(theme::WINDOW_WIDTH).show(ctx, |ui| {
            ui.label(projekt_i18n::t!("dialog.component.path_hint"));
            let field = theme::path_field(ui, &mut d.path, file_dialogs::known_available().then_some(&mut browse));
            field.response.request_focus();
            validate = field.submitted;
            theme::window_actions(ui, |ui| {
                validate |= theme::button_primary(ui, true, &if d.exported.is_some() { projekt_i18n::t!("dialog.component.export_button") } else { projekt_i18n::t!("dialog.component.import_button") }).clicked();
                undo = ui.button(projekt_i18n::t!("dialog.cancel")).clicked();
            });
        });
        undo |= shown.closed || escape;
        if browse {
            let (path, save) = (d.path.clone(), d.exported.is_some());
            self.browse_field(FileChoice::ComponentField, &path, save);
        } else if undo {
            self.component_dialog = None;
        } else if validate {
            let d = self.component_dialog.take().expect("dialog open");
            let path = PathBuf::from(d.path.trim());
            match d.exported {
                Some(c) => self.export_component(c, &path),
                None => self.import_path(&path),
            }
        }
    }

    /// Flushes pending code edits, then undoes one revision (shared by the actions and the output window).
    fn undo_now(&mut self) {
        self.send_code(true);
        if let Err(e) = self.project.history.undo() {
            self.report(e.to_string());
        }
    }

    /// Flushes pending code edits, then redoes one revision.
    fn redo_now(&mut self) {
        self.send_code(true);
        if let Err(e) = self.project.history.redo() {
            self.report(e.to_string());
        }
    }

    /// Key M in the output window of `output`: enters the mapping mode with the handles on that
    /// window (taking them from the viewer if they were there), or leaves it.
    fn toggle_mapping(&mut self, output: NodeId) {
        if !mapping_allowed(self.performance.active) {
            return;
        }
        if self.mapping.shows_on(output, crate::mapping::Surface::Output) {
            self.mapping.stop();
            return;
        }
        self.mapping.start(self.project.history.graph(), output, &self.selection, crate::mapping::Surface::Output);
    }

    /// Viewer button: enters the mapping mode with the handles on the viewer image, or leaves it.
    /// The output aligned: the one already in the mode, else the open output window, else the first output.
    fn toggle_mapping_viewer(&mut self) {
        if !mapping_allowed(self.performance.active) {
            return;
        }
        let current = self.mapping.active_output();
        if current.is_some_and(|o| self.mapping.shows_on(o, crate::mapping::Surface::Viewer)) {
            self.mapping.stop();
            return;
        }
        let Some(n) = self.outputs_by_priority().first().copied() else { return };
        self.mapping.start(self.project.history.graph(), n, &self.selection, crate::mapping::Surface::Viewer);
    }

    /// Runs the actions of the performance view keys (F10, GO, Back, pads, black).
    fn run_performance_keys(&mut self, actions: &[crate::performance_view::keys::Action]) {
        for a in actions {
            match *a {
                crate::performance_view::keys::Action::Toggle => self.performance.toggle(&mut self.panels),
                other => {
                    if let Err(e) = self.performance.run(other, &mut self.project.history, &mut self.cues, self.remote.black) {
                        self.report(e);
                    }
                }
            }
        }
    }

    /// One window per open output node, each fullscreen on the screen chosen
    /// by its `screen` parameter (index of winit's `available_monitors()`).
    /// `main_keys`: the performance view actions already run from the main window this frame; the
    /// keys pressed while an output window has the focus run the same actions, once.
    fn show_outputs(&mut self, ctx: &egui::Context, main_keys: &[crate::performance_view::keys::Action]) {
        let performance_active = self.performance.active;
        let framing_keys = self.framing.captures_keyboard();
        let mut output_keys = Vec::new();
        // Entering the performance view ends a mapping in progress: the outputs are only shown there.
        if !mapping_allowed(self.performance.active) {
            self.mapping.stop();
        }
        let black = self.remote.black;
        self.channel_input.begin_output();
        let nodes = self.nodes_output();
        self.outputs.retain(|n, _| nodes.contains(n));
        for n in nodes {
            let Some(f) = self.outputs.get(&n).copied().filter(|f| f.open) else { continue };
            let tex = self.previews.id(n);
            let (l, h) = self.engine.size(n).unwrap_or(self.engine.resolution());
            let ratio = l as f32 / h as f32;
            let title = projekt_i18n::t!("window.output.title", path = self.project.history.graph().path(n).unwrap_or_default());
            let mut builder = crate::icon::apply(ViewportBuilder::default().with_title(title).with_inner_size([960.0, 540.0]).with_fullscreen(f.fullscreen));
            if f.fullscreen {
                // A screen change becomes a `SetMonitor` (egui compares the builders).
                builder.monitor = self.screen_of(n);
            }
            let (mut close, mut toggle, mut quit) = (false, false, false);
            let (mut map_toggle, mut outcome) = (false, crate::mapping::Outcome::default());
            let (mut undo_asked, mut redo_asked) = (false, false);
            let mapping_here = self.mapping.shows_on(n, crate::mapping::Surface::Output);
            let size = (l, h);
            ctx.show_viewport_immediate(ViewportId::from_hash_of(("projekt-output", n.0)), builder, |ui, _class| {
                self.calibration.escape(ui.ctx());
                let window = ui.max_rect();
                // Performance view keys pressed while this window has the focus (F10, Space...).
                if !framing_keys {
                    let typing = ui.ctx().egui_wants_keyboard_input();
                    output_keys.extend(crate::performance_view::keys::read(ui.ctx(), performance_active, typing));
                }
                ui.ctx().input(|i| {
                    close |= i.viewport().close_requested();
                    toggle |= i.key_pressed(Key::F11);
                    // Escape leaves the mapping mode first, not the fullscreen.
                    quit |= f.fullscreen && !mapping_here && i.key_pressed(Key::Escape);
                    self.channel_input.observe_output(i, i.viewport().focused.unwrap_or(false), window);
                });
                // M enters or leaves the mapping mode; Ctrl+Z / Ctrl+Y work in this window while it is on.
                map_toggle = ui.ctx().input_mut(|i| i.consume_key(Modifiers::NONE, Key::M));
                if mapping_here {
                    (redo_asked, undo_asked) = ui.ctx().input_mut(|i| {
                        let r = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y);
                        (r, !r && i.consume_key(Modifiers::COMMAND, Key::Z))
                    });
                }
                egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::BLACK)).show(ui, |ui| {
                    let area = ui.max_rect();
                    ui.painter().rect_filled(area, 0.0, Color32::BLACK);
                    if let Some(t) = tex {
                        let r = adjust(area, ratio);
                        ui.painter().image(t, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    // Master fade to black: an opaque black veil over the image.
                    if black > 0.0 {
                        ui.painter().rect_filled(area, 0.0, Color32::from_black_alpha((black * 255.0).round() as u8));
                    }
                    // Mapping handles: painted by the interface only, never in the texture shared or exported.
                    if mapping_here && !map_toggle {
                        outcome = self.mapping.show(ui, area, adjust(area, ratio), size, &mut self.project.history, true);
                        map_toggle |= outcome.quit;
                    }
                });
            });
            self.mapping_outcome(outcome);
            if redo_asked {
                self.redo_now();
            } else if undo_asked {
                self.undo_now();
            }
            if map_toggle {
                self.toggle_mapping(n);
            }
            let f = self.outputs.entry(n).or_default();
            if close {
                *f = WindowOutput::default();
                if self.mapping.shows_on(n, crate::mapping::Surface::Output) {
                    self.mapping.stop();
                }
            } else if toggle {
                f.fullscreen = !f.fullscreen;
            } else if quit {
                f.fullscreen = false;
            }
        }
        let output_keys = crate::performance_view::keys::from_outputs(main_keys, &output_keys);
        self.run_performance_keys(&output_keys);
    }
}

/// Command to add a node in the component `level` (root if `None`).
fn g_add(g: &projekt_graph::Graph, kind: &str, position: [f32; 2], level: Option<NodeId>) -> Result<Command, String> {
    g.add_command(kind, position, level).map_err(|e| e.to_string())
}

/// Paints the arrow column and the icon of a tree row at `depth` (a component: its arrow and its
/// component icon; a node: the dot of its category; `fold`: whether the arrow is painted, and
/// open), and returns where the text starts. Every
/// row of a depth puts its text on the same left edge.
fn tree_icon(ui: &egui::Ui, g: &Graph, id: NodeId, rect: Rect, depth: usize, fold: Option<bool>) -> f32 {
    let left = rect.left() + depth as f32 * theme::SPACE_XL;
    let arrow = egui::pos2(left + theme::SPACE_M, rect.center().y);
    let icon = egui::pos2(left + theme::SPACE_XL + theme::SPACE_M, rect.center().y);
    let p = ui.painter();
    if g.is_component(id) {
        if let Some(open) = fold {
            theme::paint_arrow(p, arrow, if open { 1.0 } else { 0.0 }, theme::TEXT_SOFT);
        }
        let side = theme::SPACE_M + theme::SPACE_2XS;
        let r = Rect::from_center_size(icon, vec2(side, side));
        p.rect_stroke(r, egui::CornerRadius::same(theme::RADIUS_SMALL / 2), theme::stroke(theme::STROKE_ACCENT, theme::TEXT_SOFT), egui::StrokeKind::Inside);
        p.rect_filled(r.shrink(theme::SPACE_XS - theme::STROKE), egui::CornerRadius::same(theme::RADIUS_SMALL / 4), theme::TEXT_SOFT);
    } else if let Some(def) = g.node(id).and_then(|n| registry().get(&n.kind)) {
        p.circle_filled(icon, theme::LIST_DOT / 2.0, theme::color_category(theme::category(&def.id, &def.category)));
    }
    left + theme::SPACE_XL + theme::SPACE_XL + theme::SPACE_XS
}

/// Tree rows under `parent`: a component is a foldable row (open if it contains the displayed
/// level; its arrow folds it, its name enters it), a plain node a selectable row. Rows take the
/// whole width; the depth moves the arrow, the icon and the text together.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::only_used_in_recursion)]
fn line_tree(
    ui: &mut egui::Ui,
    g: &Graph,
    parent: Option<NodeId>,
    current: Option<NodeId>,
    selection: &[NodeId],
    depth: usize,
    go: &mut Option<NodeId>,
    lines: &mut Vec<(NodeId, String, Rect)>,
    gui_test: bool,
) {
    let mut children: Vec<&projekt_graph::Node> = g.children(parent).filter(|n| !projekt_graph::component::is_port_kind(&n.kind)).collect();
    children.sort_by_key(|a| (!g.is_component(a.id), a.name.to_lowercase()));
    for n in children {
        let component = g.is_component(n.id);
        let open_here = current == Some(n.id);
        let id = ui.make_persistent_id(("tree", n.id.0));
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, g.ancestors(current).contains(&n.id) || open_here);
        let selected = if component { open_here } else { selection.contains(&n.id) };
        let (r, rect) = theme::list_row(ui, selected, egui::Sense::click());
        let x = tree_icon(ui, g, n.id, rect, depth, Some(state.is_open()));
        let color = if open_here { theme::ACCENT } else { theme::TEXT };
        let elided = theme::list_text(ui, rect, x, &n.name, color);
        let tip = if component { projekt_i18n::t!("menu.component.enter") } else { g.path(n.id).unwrap_or_default() };
        let r = if elided { r.on_hover_text(format!("{}\n{tip}", n.name)) } else { r.on_hover_text(tip) };
        if gui_test {
            lines.push((n.id, n.name.clone(), r.rect));
        }
        if r.clicked() {
            // A click on the arrow column folds the component; elsewhere it enters it (or goes to
            // the node).
            let on_arrow = component && r.interact_pointer_pos().is_some_and(|p| p.x < rect.left() + (depth + 1) as f32 * theme::SPACE_XL);
            if on_arrow {
                state.toggle(ui);
            } else {
                *go = Some(n.id);
            }
        }
        if component {
            state.store(ui.ctx());
            if state.is_open() {
                line_tree(ui, g, Some(n.id), current, selection, depth + 1, go, lines, gui_test);
            }
        }
    }
}

/// Screens list (0: the window's own); returns the chosen value of the `screen` parameter.
fn choice_screen(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, screens: &[Screen], current: Option<usize>) -> Option<i32> {
    let text = |e: Option<usize>| match e.and_then(|i| screens.get(i)) {
        Some(x) => x.label(),
        None => projekt_i18n::t!("window.output.screen"),
    };
    let mut chosen = current;
    egui::ComboBox::from_id_salt(id).selected_text(text(current)).show_ui(ui, |ui| {
        ui.selectable_value(&mut chosen, None, text(None));
        for i in 0..screens.len() {
            ui.selectable_value(&mut chosen, Some(i), text(Some(i)));
        }
    });
    (chosen != current).then(|| chosen.map_or(0, |i| i as i32 + 1))
}

impl eframe::App for App {
    /// Called before each frame, and also when the window is minimized or hidden (eframe then
    /// does not paint, but calls `logic` on demand). MCP server requests are handled
    /// there: a tool therefore answers even with a minimized window. The server wakes the loop on
    /// each request (see `mcp::launch_with_wakeup`).
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let time = self.settings.clock.time(Instant::now());
        let handled = self.process_mcp(time);
        self.intercept_close(ctx);
        // A snapshot is read back over the next frames: the loop keeps running until it is sent.
        if handled > 0 || self.mcp.as_ref().is_some_and(|m| m.bridge.waiting()) {
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = Instant::now();
        // MIDI Learn: the control that moved binds the setting waiting for it; "Forget MIDI" unbinds.
        // A control heard while the performance view is shown (learn armed before F10) is not bound.
        if let Some((heard, Some(target))) = self.midi_learn.poll() {
            let replaced = self.project.history.graph().node(target.0).is_some_and(|n| n.expressions.contains_key(&target.1));
            let bound = if self.performance.learning_allowed() {
                crate::midi_learn::finish(&mut self.project.history, &target, &heard)
            } else {
                Err(projekt_i18n::t!("midi_learn.locked").to_string())
            };
            match bound {
                Err(e) => self.report(e),
                Ok(()) if replaced => self.notify(Level::Info, projekt_i18n::t!("midi_learn.replaced_expression")),
                Ok(()) => {}
            }
        }
        if let Some((node, param)) = binding::take_forget(&ctx)
            && let Err(e) = sync::apply(&mut self.project.history, projekt_graph::Command::UnbindParam { node, param }, None)
        {
            self.report(e);
        }
        // CPU time of the previous frame: interface, tessellation and painting, vsync wait excluded.
        if let Some(seconds) = frame.info().cpu_usage {
            self.frame_times.push(std::time::Duration::from_secs_f32(seconds.max(0.0)));
        }
        // Keyboard of the editor counts only while its window has the focus and no text is typed.
        // Typing in a text field or in a code window: the keys belong to the text, not to the graph.
        let typing = ctx.egui_wants_keyboard_input() || self.code_windows.typing() || self.framing.captures_keyboard();
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        ctx.input(|i| self.channel_input.observe_editor(i, focused && !typing));
        // Frame rate limit changed in the toolbar: surface presentation and memory.
        if self.limit_frame_rate != self.limit_surface {
            frame.set_wgpu_surface_config(self.limit_frame_rate.surface());
            self.limit_surface = self.limit_frame_rate;
            if let Err(e) = self.config.remember_limit_frame_rate(self.limit_frame_rate) {
                self.report(e);
            }
        }
        // Gentler zoom than egui's default (1/200): one wheel notch is about x1.5.
        if ctx.options(|o| o.input_options.scroll_zoom_speed) != view::SPEED_WHEEL {
            ctx.options_mut(|o| o.input_options.scroll_zoom_speed = view::SPEED_WHEEL);
        }

        // A gesture (slider, drag) lasts as long as the mouse button stays down.
        if !ctx.input(|i| i.pointer.any_down()) {
            self.gesture += 1;
        }
        let dt = ctx.input(|i| i.unstable_dt).max(1e-4);
        self.fps += (1.0 / dt - self.fps) * 0.1;

        // First: Escape gives the screen back before it means anything else.
        self.calibration.escape(&ctx);
        // Keyboard shortcuts.
        if !self.performance.active {
            self.subtitles.handle_undo_keys(&ctx);
        }
        // The framing view has the keyboard: Ctrl slows the flight down, so Ctrl + a flight key
        // (Ctrl+Z, Ctrl+S, Ctrl+Q on AZERTY...) must not undo, save or quit.
        let framing_keys = self.framing.captures_keyboard();
        let quit_shortcuts = if framing_keys { Vec::new() } else { vec![egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::Q)] };
        if ctx.options(|o| o.quit_shortcuts != quit_shortcuts) {
            ctx.options_mut(|o| o.quit_shortcuts = quit_shortcuts);
        }
        // Performance view keys: F10 switches everywhere, the others only in the view and never while
        // typing. They are taken out of the input first, so Space is GO here and not the pause.
        let performance_keys = if framing_keys { Vec::new() } else { crate::performance_view::keys::read(&ctx, self.performance.active, typing) };
        self.run_performance_keys(&performance_keys);
        self.performance.tick(now, &mut self.remote.black);
        if self.performance.animating() {
            ctx.request_repaint();
        }
        let mut actions = if framing_keys { Vec::new() } else { self.shortcuts(&ctx, typing) };
        // The performance view locks the graph: no deletion, paste or shortcut of the editor.
        if !typing && !self.performance.active {
            let (delete_pressed, tab) = ctx.input_mut(|i| {
                let s = i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace);
                let on_editor = i.pointer.hover_pos().is_some_and(|p| self.rect_editor.contains(p));
                // Tab and Shift+A both open the node search at the pointer.
                let t = on_editor && self.tab == Tab::Editor && (i.consume_key(Modifiers::NONE, Key::Tab) || i.consume_key(Modifiers::SHIFT, Key::A));
                (s, t.then(|| i.pointer.hover_pos()).flatten())
            });
            // Backspace: deletes the selection, or leaves the component if there is none.
            let back = ctx.input(|i| i.key_pressed(Key::Backspace));
            if delete_pressed && self.tab == Tab::Editor {
                if back && self.nodes_selected().is_empty() && self.level().is_some() {
                    self.up();
                } else {
                    self.delete_selection();
                }
            }
            if self.tab == Tab::Editor {
                let (ungroup, group) = ctx.input_mut(|i| {
                    let d = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::G);
                    (d, !d && i.consume_key(Modifiers::COMMAND, Key::G))
                });
                if ungroup {
                    actions.push(Act::Ungroup);
                }
                if group {
                    actions.push(Act::Group);
                }
                let (copy, cut, paste, duplicate, all, frame, home, escape, arrange) = ctx.input_mut(|i| {
                    let paste = i.events.iter().find_map(|e| if let egui::Event::Paste(t) = e { Some(t.clone()) } else { None });
                    (
                        i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
                        i.events.iter().any(|e| matches!(e, egui::Event::Cut)),
                        paste,
                        i.consume_key(Modifiers::COMMAND, Key::D),
                        i.consume_key(Modifiers::COMMAND, Key::A),
                        i.consume_key(Modifiers::NONE, Key::F),
                        i.consume_key(Modifiers::NONE, Key::Home),
                        i.key_pressed(Key::Escape),
                        i.consume_key(Modifiers::COMMAND, Key::R),
                    )
                });
                if arrange && !typing {
                    actions.push(Act::Arrange);
                }
                if copy {
                    actions.push(Act::Copy);
                }
                if cut {
                    actions.push(Act::Cut);
                }
                if let Some(t) = paste {
                    self.paste(&ctx, &t);
                }
                if duplicate {
                    actions.push(Act::Duplicate);
                }
                if all {
                    actions.push(Act::AllSelect);
                }
                if frame {
                    actions.push(Act::Frame);
                }
                if home {
                    actions.push(Act::All);
                }
                if escape && self.search_tab.is_none() {
                    self.selection_manual.clear();
                    let window = self.help || self.dialog.is_some() || self.confirmation.is_some() || self.component_dialog.is_some() || !self.scene_offers.is_empty() || !self.session_offers.is_empty();
                    if !window && self.level().is_some() {
                        self.up();
                    }
                }
            }
            if let Some(p) = tab {
                self.search_tab = Some((p, Search::default()));
            }
        }

        // Master commands, scene read in the background, then Ableton state for this round.
        // A single instant per frame: an MCP read evaluates at the same time, so it does not
        // advance the time-based nodes (feedback) beyond the frame.
        let time = self.settings.clock.time(now);
        self.sync_ableton();
        self.receive_scene();
        self.receive_audio_diagnostic(&ctx);

        // Pending code to send, then graph to editor, evaluation and previews.
        self.send_code(false);
        if let Some(remains) = self.code_windows.remains(now) {
            ctx.request_repaint_after(remains);
        }
        self.mirror.reconcile(self.project.history.graph());
        // True rate bound: as long as the period has not elapsed since the last
        // evaluation, the UI is redrawn (input events included) but the graph is
        // not re-evaluated, the output keeps its last frame.
        let evaluate = self.limit_frame_rate.must_evaluate(now, self.last_evaluation);
        let frame_start = now;
        let mut evaluated = 0;
        let mut ms_evaluation = 0.0;
        if evaluate {
        self.last_evaluation = now;
        if self.profile.as_ref().is_some_and(|p| p.gpu) {
            // Measurement: the GPU work of the previous frame is finished before timing.
            let _ = self.rs.device.poll(wgpu::PollType::wait_indefinitely());
        }
        let t0 = Instant::now();
        self.engine.set_project_folder(self.project.path.as_deref().and_then(std::path::Path::parent));
        let ids: Vec<NodeId> = self.project.history.graph().nodes().map(|n| n.id).collect();
        // What is computed this frame (see `preview_modes::needs`): projector outputs
        // (with their dependencies, which the engine adds), the viewer and the previews animated by
        // the mode, at a limited rate. `PROJEKT_PREVIEWS=all` keeps the old behavior.
        let old = self.previews_all;
        self.hover = self.node_hovered(&ctx);
        // Sharing outputs (NDI, Spout, v4l2loopback) send every frame, shown or not.
        let mut outputs = self.nodes_output();
        outputs.extend(self.project.history.graph().nodes().filter(|n| crate::share_input::SENDING_KINDS.contains(&n.kind.as_str())).map(|n| n.id));
        let visible = if old { Vec::new() } else { self.nodes_a_preview() };
        let graph = self.project.history.graph();
        let revision = graph.revision();
        if self.content.0 != revision {
            self.content = (revision, preview_modes::content_key(graph));
        }
        let content = self.content.1;
        let without_image = if old { Vec::new() } else { self.first_images.pending(graph, &self.engine, &visible, content, now) };
        // A deleted node (selected, pinned) is not asked to the engine, which would refuse the frame.
        let hover = self.hover.filter(|n| graph.node(*n).is_some());
        let selection: Vec<NodeId> = self.selection.iter().copied().filter(|n| graph.node(*n).is_some()).collect();
        let pinned: BTreeSet<NodeId> = self.pinned.iter().copied().filter(|n| graph.node(*n).is_some()).collect();
        let needs = preview_modes::needs(&Situation {
            mode: if old { PreviewMode::All } else { self.settings.mode },
            all: &ids,
            outputs: &outputs,
            visible: &visible,
            without_image: &without_image,
            selection: &selection,
            hover,
            pinned: &pinned,
        });
        let scale = self.transform.scaling * ctx.pixels_per_point();
        let px: Vec<f32> = crate::previews::display_widths(self.project.history.graph(), self.level(), &visible).iter().map(|w| w * scale).collect();
        let widths: Vec<u32> = px.iter().map(|p| (p.max(1.0).ceil() as u32).next_power_of_two()).collect();
        let previews_due = now.duration_since(self.previews_maj) >= PERIOD_PREVIEWS
            || revision != self.previews_revision
            || widths != self.previews_widths
            || visible != self.previews_nodes
            || needs.animated != self.previews_animated;
        // A single evaluation per frame: the animated previews are added to it at a limited rate.
        let mut to_evaluate: Vec<NodeId> = needs.continuous.iter().copied().collect();
        to_evaluate.extend(self.framing.nodes_to_evaluate(self.project.history.graph()).into_iter().filter(|n| !needs.continuous.contains(n)));
        if previews_due {
            to_evaluate.extend(needs.animated.iter().copied());
        }
        self.engine.set_input(self.channel_input.frame());
        // Cues asked by the `channels.cue` nodes, then the values of the fade for this frame.
        for e in self.cues.frame(&mut self.project.history, &mut self.engine) {
            self.report(e);
        }
        // MIDI triggers of the panels (pads, GO), fired whether the window is open or not.
        let learning = self.midi_learn.is_waiting();
        self.panels.monitor_midi(self.performance.active);
        for e in self.panels.frame(&ctx, &mut self.project.history, &mut self.cues, learning, self.performance.learning_allowed()) {
            self.report(e);
        }
        if let Some(o) = self.framing.param_overrides(self.project.history.graph()) {
            self.engine.set_param_overrides(&o);
        }
        match self.engine.evaluate(self.project.history.graph(), time, &to_evaluate) {
            Ok(r) => evaluated += r.recomputed.len(),
            Err(e) => self.report(e.to_string()),
        }
        if previews_due {
            if !old {
                // Change of what is rendered (not a mere move): all visible thumbnails are redone;
                // otherwise only the animated ones, those that just stopped being animated (their
                // last frame) and those whose size changed (the others keep their last frame).
                let complete = content != self.previews_content;
                let refresh: Vec<NodeId> = if complete { visible.clone() } else { needs.animated.union(&self.previews_animated).copied().collect() };
                self.previews.reduce(&mut self.engine, &self.rs, &visible, &refresh, &needs.animated, &px);
            }
            self.previews_maj = now;
            self.previews_revision = revision;
            self.previews_content = content;
            self.previews_widths = widths;
            self.previews_nodes = visible;
            self.previews_animated = needs.animated;
        }
        if self.profile.as_ref().is_some_and(|p| p.gpu) {
            // Measurement: wait for the GPU work to finish to count its cost in the evaluation.
            let _ = self.rs.device.poll(wgpu::PollType::wait_indefinitely());
        }
        for &n in &ids {
            self.curves.save(n, time, self.engine.channels(n));
        }
        self.follow_silences(Instant::now());
        self.curves.keep(|n| self.project.history.graph().node(n).is_some());
        self.time_rendered_ms += (t0.elapsed().as_secs_f32() * 1000.0 - self.time_rendered_ms) * 0.1;
        ms_evaluation = t0.elapsed().as_secs_f64() * 1000.0;
        }
        let t1 = Instant::now();
        // New engine nodes (outputs): their textures are registered without waiting.
        self.previews.update(&self.engine, self.project.history.graph(), &self.rs);
        let ms_previews = t1.elapsed().as_secs_f64() * 1000.0;
        self.ms_editor = 0.0;

        // UI.
        // The performance view shows nothing of the editor chrome (menu, update banner, tool bar,
        // status bar): its own thin bar is the only one, F10 and its exit button leave it.
        // Hiding the update banner there is deliberate: no install prompt during a set; it shows
        // again when the view is left.
        if !self.performance.active {
            egui::Panel::top("menu").show(ui, |ui| actions.extend(self.menu(ui)));
        }
        self.probe_update(&ctx);
        if !self.performance.active {
            if self.maj.banner || self.maj.installing() {
                egui::Panel::top("update").show(ui, |ui| self.banner_update(ui));
            }
            egui::Panel::top("tools").show(ui, |ui| actions.extend(self.bar_tools(ui)));
            egui::Panel::bottom("state").show(ui, |ui| self.bar_state(ui));
        }
        if self.mep.left_open && !self.performance.active {
            let r = egui::Panel::left("tree")
                .frame(theme::frame_side_panel())
                .default_size(self.mep.left)
                .size_range(crate::layout::WIDTH_MIN..=crate::layout::WIDTH_MAX)
                .show(ui, |ui| actions.extend(self.panel_left(ui)));
            self.mep.left = r.response.rect.width();
        }
        if !self.performance.active {
            let r = egui::Panel::right("parameters")
                .frame(theme::frame_side_panel())
                .default_size(self.mep.right)
                .size_range(crate::layout::WIDTH_MIN..=crate::layout::WIDTH_MAX)
                .show(ui, |ui| self.panel_params(ui));
            self.mep.right = r.response.rect.width();
        }
        egui::CentralPanel::default().show(ui, |ui| {
            if self.performance.active {
                self.rect_work_y = Some(ui.max_rect().y_range());
                self.show_performance(ui);
                return;
            }
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Editor, projekt_i18n::t!("tabs.editor.label"))
                    .on_hover_text(projekt_i18n::t!("tabs.editor.tooltip"));
                ui.selectable_value(&mut self.tab, Tab::Viewer, projekt_i18n::t!("tabs.viewer.label"))
                    .on_hover_text(projekt_i18n::t!("tabs.viewer.tooltip"));
                // Editor shortcuts: a secondary note, set apart from the tabs (right side, small),
                // only where they apply.
                if self.tab == Tab::Editor {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(egui::RichText::new(projekt_i18n::t!("editor.shortcuts_hint")).small().weak()).truncate());
                    });
                }
            });
            self.rect_work_y = Some(egui::Rangef::new(ui.min_rect().bottom() + ui.spacing().item_spacing.y, ui.max_rect().bottom()));
            match self.tab {
                Tab::Editor => {
                    let t = Instant::now();
                    self.editor(ui);
                    self.ms_editor = t.elapsed().as_secs_f64() * 1000.0;
                }
                Tab::Viewer => self.viewer(ui),
            }
        });
        // The mapping on the viewer ends once the viewer is no longer shown (another tab).
        if self.tab != Tab::Viewer && self.mapping.active_output().is_some() && self.mapping.surface() == crate::mapping::Surface::Viewer {
            self.mapping.stop();
        }
        if self.tab == Tab::Editor && !self.performance.active {
            let level = self.level();
            let errors =
                comments::show(&ctx, self.rect_editor, self.transform, &mut self.project.history, &mut self.comments, self.gesture, level);
            for e in errors {
                self.report(e);
            }
        }
        for e in comments::window_edit(&ctx, &mut self.project.history, &mut self.comments) {
            self.report(e);
        }
        self.window_help(&ctx);
        self.state_empty(&ctx);
        self.menu_fil(&ctx);
        self.channel_drop(&ctx);
        self.expressions.settle(&mut self.project.history, ctx.cumulative_pass_nr());
        if let Some(e) = self.surfaces_panel.settle(&mut self.project.history, ctx.cumulative_pass_nr()) {
            self.report(e);
        }
        self.handle_drops(&ctx);
        if let Some(gui_test) = self.gui_test.as_ref() {
            let dropped = gui_test.drop_request();
            if !dropped.is_empty() && self.performance.active {
                self.notify(Level::Warning, projekt_i18n::t!("perfview.locked.message"));
            } else if !dropped.is_empty() {
                let origin = self.point_drop(&ctx);
                let on = ctx.input(|i| i.pointer.latest_pos()).filter(|p| self.rect_editor.contains(*p));
                self.drop_files(dropped, origin, on);
            }
        }
        self.remember_layout(&ctx);
        self.remember_performance();
        self.show_window_ableton(&ctx);
        self.show_window_performance(&ctx);
        if !self.performance.active {
            let selection = self.nodes_selected();
            let level = self.level();
            for e in self.cues.window(&ctx, &mut self.project.history, &selection, level) {
                self.report(e);
            }
        }
        if !self.performance.active {
            let docked = (self.tab == Tab::Editor).then_some(self.rect_editor);
            let mut env = crate::panels::Env {
                history: &mut self.project.history,
                engine: &self.engine,
                cues: &mut self.cues,
                learn: &mut self.midi_learn,
                gesture: self.gesture,
                learn_allowed: self.performance.learning_allowed(),
            };
            for e in self.panels.show(&ctx, docked, &mut env) {
                self.report(e);
            }
        }
        {
            let folder = self.project.path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
            if let Some(notice) = self.export_window.ui(&ctx, self.project.history.graph(), folder.as_deref()) {
                self.notify(Level::Warning, notice);
            }
        }
        // The computation goes on during a performance, without its window.
        if !self.performance.active {
            let answer = self.depth_window.ui(&ctx);
            if let Some(notice) = answer.notice {
                self.notify(Level::Warning, notice);
            }
            if let Some((source, result)) = answer.add {
                let text = result.display().to_string();
                let file = self.engine.project_folder().map_or(text.clone(), |d| projekt_engine::files::relativize(&text, d));
                let added = crate::depth_window::command_reader(self.project.history.graph(), &source, file)
                    .and_then(|(cmd, id)| apply(&mut self.project.history, cmd, None).map(|_| id));
                match added {
                    Ok(id) => {
                        self.selection_manual = vec![id];
                        self.selection = self.selection_manual.clone();
                        self.depth_window.added();
                    }
                    Err(e) => self.report(e),
                }
            }
        }
        if self.projectors.is_open() && !self.performance.active {
            match self.projectors.ui(&ctx, self.project.history.graph(), &self.screens) {
                Some(Ok(cmd)) => match apply(&mut self.project.history, cmd, None) {
                    Ok(c) => {
                        self.selection_manual = c.into_iter().collect();
                        self.selection = self.selection_manual.clone();
                    }
                    Err(e) => self.report(e),
                },
                Some(Err(e)) => self.report(e),
                None => {}
            }
        }
        {
            let shown = self.calibration.frame(&ctx, self.performance.active, self.project.path.as_deref(), &self.screens);
            for notice in shown.notices {
                self.notify(Level::Warning, notice);
            }
            if shown.performance_asked {
                self.performance.toggle(&mut self.panels);
            }
            let straighten = self.calibration.straighten_window(&ctx, self.performance.active, self.project.history.graph(), &|n| self.engine.size(n), &self.screens);
            match straighten.map(|cmd| cmd.and_then(|cmd| apply(&mut self.project.history, cmd, None))) {
                Some(Ok(created)) => {
                    self.selection_manual = created.into_iter().collect();
                    self.selection = self.selection_manual.clone();
                }
                Some(Err(e)) => self.report(e),
                None => {}
            }
        }
        let engine = &self.engine;
        if let Some(n) = self.calibration.facade.show(&ctx, &mut self.project.history, self.performance.active, self.project.path.as_deref(), &|n| engine.size(n)) {
            self.go_at_node(n);
        }
        self.search_tab(&ctx);
        self.window_dialog(&ctx);
        self.window_confirmation(&ctx);
        self.window_drafts(&ctx);
        self.window_update_notes(&ctx);
        self.window_update_confirmation(&ctx);
        for a in actions {
            self.run(&ctx, a);
        }
        self.button_up(&ctx);
        self.receive_file_chosen();
        self.receive_scene_chosen();
        self.receive_file_choice();
        self.window_component(&ctx);
        self.show_outputs(&ctx, &performance_keys);
        let docked = (self.tab == Tab::Editor).then_some(self.rect_editor);
        // The performance view locks the graph: these windows (which write it) are neither drawn nor
        // processed, and come back, state intact, when the view is left.
        if !self.performance.active {
            for e in self.code_windows.show(&ctx, &mut self.project.history, &self.engine, docked, Instant::now()) {
                self.report(e);
            }
            let (previews, time) = (&self.previews, self.settings.clock.time(Instant::now()));
            let env = crate::framing::Env { history: &mut self.project.history, engine: Some(&self.engine), texture: &|n| previews.id(n), clock: &mut self.settings.clock, time };
            self.framing.set_calibration(self.project.path.as_deref(), &self.screens);
            for e in self.framing.show(&ctx, env) {
                self.report(e);
            }
            self.show_subtitles(&ctx);
        }
        self.toasts.show(&ctx);

        // Live recordings whose node was deleted or whose project was replaced: their failures are
        // reported here, once each.
        for failure in projekt_video::export::take_abandoned_failures() {
            self.report(failure);
        }

        // Automatic save.
        if self.main().needs_autosave() && self.last_backup.elapsed() > AUTOSAVE {
            self.last_backup = Instant::now();
            if let Err(e) = self.back_up_auto() {
                self.report(e);
            }
        }
        self.back_up_scene(false);
        if self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        if let Some(p) = self.profile.as_mut() {
            p.image([ms_evaluation, ms_previews, self.ms_editor, frame_start.elapsed().as_secs_f64() * 1000.0], evaluated);
        }
        // Rendering continues at the chosen rate, even when the editor does not move. The limit
        // counts from the start of the frame: a 60 fps frame lasts 1/60 s in total.
        match self.limit_frame_rate.period() {
            Some(period) => ctx.request_repaint_after(period.saturating_sub(self.last_evaluation.elapsed())),
            None => ctx.request_repaint(),
        }
    }

    fn on_exit(&mut self) {
        self.commit_typing();
        if self.changes_discarded {
            // "Do not save": the refused changes of the main project and of the scene stay out of
            // the session copy, and the scene draft goes.
            self.scene_drafts.abandon();
            let document = self.main.as_ref().unwrap_or(&self.project);
            let _ = document.write_discarded_autosave(&self.config);
        } else {
            let _ = self.back_up_auto();
            self.back_up_scene(true);
        }
        if self.changes_discarded || !self.main().modified() {
            self.config.remove_own_session_copy();
        }
        // The live recordings are closed here, and only here: see `finish_live`.
        let unfinished = projekt_video::export::finish_live(crate::export_window::CLOSE_RECORDINGS);
        self.config.remember_unfinished_recordings(&unfinished);
    }
}

/// Rectangle of ratio `ratio` centered in `area` (black bars, without distortion).
/// Nodes with a visible preview: the selection (without unknown ids), then, if
/// the editor is displayed, the nodes of level `level` that touch `view` (`None`: all), with
/// the preview of the output of each visible component. No duplicates, by id.
pub fn choose_previews(
    g: &Graph,
    level: Option<NodeId>,
    selection: &[NodeId],
    editor_displayed: bool,
    view: Option<Rect>,
) -> Vec<NodeId> {
    let mut v: Vec<NodeId> = selection.iter().copied().filter(|n| g.node(*n).is_some()).collect();
    if editor_displayed {
        for n in g.children(level) {
            let rect = Rect::from_min_size(pos2(n.position[0], n.position[1]), vec2(sync::SIZE_NODE[0] + 80.0, sync::SIZE_NODE[1] + 160.0));
            if view.is_none_or(|z| z.intersects(rect)) {
                v.push(n.id);
                if (g.is_component(n.id) || g.is_replicator(n.id))
                    && let Some(s) = view::component_preview(g, n.id)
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

/// Target of "Up" from level `level`: the parent level of the open component, and that
/// component, to select on leaving. `None` at the root (nothing to go up to).
pub fn target_up(g: &Graph, level: Option<NodeId>) -> Option<(Option<NodeId>, NodeId)> {
    let c = level?;
    Some((g.parent_of(c), c))
}

/// Target of "Go to node `n`" from level `level`: the level that contains `n`, and whether
/// the level must change (otherwise only framing). `None` if `n` does not exist.
pub fn target_go_at_node(g: &Graph, level: Option<NodeId>, n: NodeId) -> Option<(Option<NodeId>, bool)> {
    let parent = g.node(n)?.parent;
    Some((parent, parent != level))
}

pub fn adjust(area: Rect, ratio: f32) -> Rect {
    if area.width() <= 0.0 || area.height() <= 0.0 || ratio <= 0.0 {
        return area;
    }
    let size = if area.width() / area.height() > ratio {
        vec2(area.height() * ratio, area.height())
    } else {
        vec2(area.width(), area.width() / ratio)
    };
    Rect::from_center_size(area.center(), size)
}

fn menu_search(ui: &mut egui::Ui, text: &mut Search, in_component: bool) -> Option<String> {
    theme::popup_title(ui, &projekt_i18n::t!("editor.add_node"));
    view::menu_add(ui, text, true, in_component)
}

/// What the search popup offers besides the node types: a note or a frame added at the pointer,
/// like a node. The other graph actions (paste, select all, arrange, frame all) are in the Edit
/// menu and have their shortcuts: they are not repeated here.
fn menu_extra(ui: &mut egui::Ui) -> Option<CommentKind> {
    ui.separator();
    // Menu entries, not framed buttons.
    ui.visuals_mut().button_frame = false;
    let mut picked = None;
    for (text, help, kind) in [
        (projekt_i18n::t!("node.menu.add_note.label"), projekt_i18n::t!("node.menu.add_note.tooltip"), CommentKind::Note),
        (projekt_i18n::t!("node.menu.add_frame.label"), projekt_i18n::t!("node.menu.add_frame.tooltip"), CommentKind::Frame),
    ] {
        if theme::menu_item(ui, &text, None, true).on_hover_text(help).clicked() {
            picked = Some(kind);
        }
    }
    picked
}

/// Default size of a note or a frame, in graph units.
fn comment_size(kind: CommentKind) -> [f32; 2] {
    if kind == CommentKind::Note { [220.0, 120.0] } else { [420.0, 280.0] }
}

/// Dropdown of nodes for an `Int` parameter that designates a node (0 = none).
fn picker_node(ui: &mut egui::Ui, p: &ParamDef, current: &ParamValue, nodes: &[(NodeId, String)], none: &str, actions: usize) -> Option<ParamValue> {
    let current = match current {
        ParamValue::Int(v) => *v,
        _ => 0,
    };
    let name = |v: i32| match nodes.iter().find(|(id, _)| id.0 as i64 == v as i64) {
        _ if v == 0 => none.to_string(),
        Some((id, name)) => format!("{name} (#{})", id.0),
        None => projekt_i18n::t!("param.input.missing", id = v),
    };
    label_param(ui, &p.label, false, ui.available_width());
    let mut x = current;
    egui::ComboBox::from_id_salt(("node", &p.id)).selected_text(name(current)).width(ui.available_width() - theme::param_actions_width(actions)).show_ui(ui, |ui| {
        ui.selectable_value(&mut x, 0, name(0));
        for (id, n) in nodes {
            ui.selectable_value(&mut x, id.0 as i32, format!("{n} (#{})", id.0));
        }
    });
    ui.add_space(theme::PARAM_ROW_GAP);
    (x != current).then_some(ParamValue::Int(x))
}

/// Collapsible groups of the parameters panel, in display order: the code of a shader or a script
/// first (its button would otherwise sit under all the settings), then the settings, then the
/// resolution.
const GROUPS: [&str; 3] = ["code", "params", "resolution"];

/// Displayed title of a parameter group (see [`GROUPS`]).
fn group_title(group: &str) -> String {
    match group {
        "resolution" => projekt_i18n::t!("panel.params.resolution"),
        "code" => projekt_i18n::t!("panel.params.code"),
        _ => projekt_i18n::t!("panel.params.group.settings"),
    }
}

/// Group of a parameter: resolution and code (shader) have their own.
fn group_of(kind: &str, p: &ParamDef) -> &'static str {
    if p.id == resolution::PARAM_RESOLUTION || p.id == resolution::PARAM_WIDTH || p.id == resolution::PARAM_HEIGHT {
        "resolution"
    } else if p.id == "code" && matches!(kind, "texture.shader" | "texture.compute" | "texture.glsl" | "channels.script") {
        "code"
    } else {
        "params"
    }
}

/// Channel choice waiting at the point where a wire was dropped on a parameter row.
#[derive(Clone)]
struct ChannelMenu {
    node: NodeId,
    /// Binding keys offered (a colour: its components and the whole), with their label.
    keys: Vec<(String, String)>,
    /// Key chosen (given at once when there is only one).
    key: Option<String>,
    source: NodeId,
    channels: Vec<String>,
    /// Channel chosen: what is left to confirm is the replacement of an expression.
    channel: Option<String>,
    pos: egui::Pos2,
}

/// Publishes a parameter row as a drop target for Channels wires and, while one is dragged,
/// highlights it (stronger under the pointer).
fn drop_row(ui: &egui::Ui, node: NodeId, param: &str, rect: Rect) {
    let rect = rect.intersect(ui.clip_rect());
    if !rect.is_positive() {
        return;
    }
    let ctx = ui.ctx();
    if ctx.input(|i| i.pointer.primary_down()) && view::channel_drag(ctx).is_some() {
        let over = ctx.input(|i| i.pointer.latest_pos()).is_some_and(|p| rect.contains(p));
        let color = theme::MODULATION;
        ui.painter().rect(
            rect.expand(theme::SPACE_2XS),
            egui::CornerRadius::same(theme::RADIUS_SMALL),
            color.gamma_multiply(if over { 0.30 } else { 0.10 }),
            theme::stroke(if over { theme::STROKE_STRONG } else { theme::STROKE }, color.gamma_multiply(if over { 1.0 } else { 0.5 })),
            egui::StrokeKind::Outside,
        );
    }
    binding::publish_row(ctx, binding::DropRow { node, param: param.to_string(), rect });
}

/// Error or warning box of the panel: colored title and wrapped message.
fn diagnostic(ui: &mut egui::Ui, title: &str, message: &str, color: Color32, text: Color32) {
    theme::frame_diagnostic(color).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(egui::RichText::new(title).strong().color(text));
        ui.add(egui::Label::new(egui::RichText::new(message).color(text)).wrap());
    });
    ui.add_space(theme::SPACE_S);
}

/// Actions drawn at the end of a setting line, in the action column of the panel: `count`
/// buttons or empty slots (every setting of a panel has the same count, so that the value
/// column lines up), drawn by `draw`.
struct Actions<'a> {
    count: usize,
    draw: &'a mut dyn FnMut(&mut egui::Ui),
}

impl Actions<'_> {
    fn width(&self) -> f32 {
        theme::param_actions_width(self.count)
    }

    fn show(&mut self, ui: &mut egui::Ui) {
        if self.count > 0 {
            (self.draw)(ui);
        }
    }
}

/// A setting without actions (multiple selection).
fn no_action(_: &mut egui::Ui) {}

/// Label of a setting: body text, wrapped within `width`, in the modulation colour (with its
/// icon) when the setting is driven by a channel.
fn label_param(ui: &mut egui::Ui, label: &str, modulated: bool, width: f32) {
    ui.allocate_ui_with_layout(vec2(width, theme::CONTROL_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(width);
        ui.spacing_mut().item_spacing.x = theme::SPACE_S;
        if modulated {
            theme::icon_modulation(ui, theme::MODULATION);
        }
        let color = if modulated { theme::MODULATION } else { theme::TEXT };
        ui.add(egui::Label::new(egui::RichText::new(label).color(color)).wrap());
    });
}

/// Value change per point dragged in a numeric field, from the range of the parameter: fine
/// enough to set hundredths on a range of -100 to 100 with Shift (egui divides the speed by 10).
fn drag_speed(range: Option<(f32, f32)>) -> f64 {
    match range {
        Some((a, b)) => (f64::from(b - a) / 2000.0).clamp(0.0001, 1.0),
        None => 0.01,
    }
}

/// Decimals shown by the numeric field of a parameter: two for every parameter (fields of the
/// panel read alike, and a field does not change look when its value becomes whole), more only
/// when the value itself needs them (a typed 0.125 stays 0.125).
fn decimals(value: f32) -> usize {
    (MIN_DECIMALS..=MAX_DECIMALS)
        .find(|d| {
            let scaled = f64::from(value) * 10f64.powi(*d as i32);
            // Tolerance: the precision of an f32 at this magnitude, never below 1e-3.
            let tolerance = (scaled.abs() * f64::from(f32::EPSILON)).max(1e-3);
            (scaled - scaled.round()).abs() < tolerance
        })
        .unwrap_or(MAX_DECIMALS)
}

/// Fewest and most decimals a numeric field of the panel shows.
const MIN_DECIMALS: usize = 2;
const MAX_DECIMALS: usize = 4;

/// Suffix of a value: the unit after a space, glued for a degree sign.
fn unit_suffix(unit: Option<&str>) -> String {
    match unit {
        Some("°") => "°".to_string(),
        Some(u) => format!(" {u}"),
        None => String::new(),
    }
}

/// Precise numeric field of a parameter: typed with the keyboard or dragged (Shift: 10 times
/// finer), with the decimals of [`decimals`].
fn drag_float<'a>(value: &'a mut f32, range: Option<(f32, f32)>, formula: &'a Formula) -> egui::DragValue<'a> {
    let d = decimals(*value);
    // Clipped while typing: a field grown with a long text (a formula) would widen the panel.
    let field = egui::DragValue::new(value).speed(drag_speed(range)).min_decimals(d).max_decimals(d).custom_parser(|t| number_or_formula(t, formula)).clip_text(true);
    match range {
        Some((a, b)) => field.range(a..=b),
        None => field,
    }
}

/// Text typed after a leading `=` in a numeric field: the start of an expression.
type Formula = std::cell::RefCell<Option<String>>;

/// Reads the text typed in a numeric field: a number (spaces ignored, typographic minus
/// accepted, like egui), or, after a leading `=`, an expression noted in `formula`.
fn number_or_formula(text: &str, formula: &Formula) -> Option<f64> {
    if let Some(start) = text.trim_start().strip_prefix('=') {
        *formula.borrow_mut() = Some(start.trim_start().to_string());
        return None;
    }
    let number: String = text.chars().filter(|c| !c.is_whitespace()).map(|c| if c == '\u{2212}' { '-' } else { c }).collect();
    number.parse().ok()
}

/// Fields of a vector: the components computed by an expression only show their value. Returns
/// true if an entered one changed; a component given a formula notes it in `typing`.
fn fields_vector(ui: &mut egui::Ui, values: &mut [f32], range: Option<(f32, f32)>, width: f32, typing: Option<&mut ExpressionTyping>) -> bool {
    let Some(typing) = typing else { return fields_numeric(ui, values, range, width) };
    let n = values.len() as f32;
    let field = ((width - theme::PARAM_GAP * (n - 1.0)) / n).max(theme::SPACE_2XL);
    let mut changed = false;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = theme::PARAM_GAP;
        for (i, value) in values.iter_mut().enumerate() {
            let driven = typing.components.iter().any(|v| v.component.is_some_and(|(c, _)| c == i));
            let formula = Formula::default();
            let mut shown = if driven { typing.live.as_ref().and_then(|v| binding::component(v, i)).map_or(*value, |v| (v * 100.0).round() / 100.0) } else { *value };
            let edited = ui.add_enabled_ui(!driven, |ui| ui.add_sized([field, theme::CONTROL_HEIGHT], drag_float(&mut shown, range, &formula)).changed()).inner;
            if edited && !driven {
                *value = shown;
                changed = true;
            }
            if let Some(text) = formula.into_inner() {
                typing.started = Some((Some(i), text));
            }
        }
    });
    changed
}

/// Numeric fields of equal width across `width` (points, vectors of several nodes).
fn fields_numeric(ui: &mut egui::Ui, values: &mut [f32], range: Option<(f32, f32)>, width: f32) -> bool {
    let n = values.len() as f32;
    let field = ((width - theme::PARAM_GAP * (n - 1.0)) / n).max(theme::SPACE_2XL);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = theme::PARAM_GAP;
        let ignored = Formula::default();
        values.iter_mut().map(|c| ui.add_sized([field, theme::CONTROL_HEIGHT], drag_float(c, range, &ignored)).changed()).fold(false, |a, b| a | b)
    })
    .inner
}

/// List of points: count, collapsible table to edit each x / y, and a reset button. Returns the
/// new list when something changed (a drag gives one change per frame, merged into a single
/// undo step by the history). Graphical editing comes with the mapping mode.
fn field_points(ui: &mut egui::Ui, p: &ParamDef, points: &[[f32; 2]], range: Option<(f32, f32)>, width: f32) -> Option<ParamValue> {
    let mut edited = points.to_vec();
    let mut changed = false;
    ui.allocate_ui_with_layout(vec2(width, theme::CONTROL_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.label(projekt_i18n::t!("param.points.count", n = points.len()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let reset = ui.add_enabled(*points != *default_points(p), egui::Button::new(projekt_i18n::t!("param.points.reset")));
            if reset.on_hover_text(projekt_i18n::t!("param.points.reset_tooltip")).clicked() {
                edited = default_points(p).to_vec();
                changed = true;
            }
        });
    });
    theme::section(ui, ui.make_persistent_id(("points", &p.id)), &projekt_i18n::t!("param.points.table"), false, |ui| {
        let row_height = theme::CONTROL_HEIGHT + ui.spacing().item_spacing.y;
        let number = theme::SPACE_2XL;
        egui::ScrollArea::vertical().max_height(row_height * 8.0).auto_shrink([false, true]).show_rows(ui, row_height, edited.len(), |ui, rows| {
            for i in rows {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::PARAM_GAP;
                    ui.add_sized([number, theme::CONTROL_HEIGHT], egui::Label::new(egui::RichText::new(format!("{}", i + 1)).color(theme::TEXT_SOFT)));
                    changed |= fields_numeric(ui, &mut edited[i], range, width - number - theme::PARAM_GAP);
                });
            }
        });
    });
    changed.then_some(ParamValue::Points(edited))
}

/// Default list of a `Points` parameter (empty for any other type).
fn default_points(p: &ParamDef) -> &[[f32; 2]] {
    match &p.default {
        ParamValue::Points(v) => v,
        _ => &[],
    }
}

/// A path under the project folder is kept relative, so the project stays movable.
fn relativize_value(p: &ParamDef, value: &mut ParamValue, project_folder: Option<&Path>) {
    if p.path.is_some()
        && let ParamValue::Text(t) = value
        && let Some(d) = project_folder
    {
        *t = projekt_engine::files::relativize(t, d);
    }
}

/// Field of a file or folder path, with its "Browse..." button; a font also has a button to go
/// back to the built-in one (empty path). The field stays editable (typing, copy and paste).
fn field_path(ui: &mut egui::Ui, p: &ParamDef, text: &mut String, browse: &mut bool, width: f32) -> bool {
    let font = p.id == "font";
    let hint = match &p.path {
        Some(PathKind::Folder) => projekt_i18n::t!("file.dialog.choose_folder"),
        _ => projekt_i18n::t!("file.dialog.choose"),
    };
    ui.allocate_ui_with_layout(vec2(width, theme::CONTROL_HEIGHT), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = theme::PARAM_GAP;
        if ui.button(projekt_i18n::t!("param.path.browse")).on_hover_text(hint).clicked() {
            *browse = true;
        }
        let mut reset = false;
        if font {
            let button = egui::Button::new(egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE);
            reset = ui.add_enabled(!text.is_empty(), button).on_hover_text(projekt_i18n::t!("param.path.builtin_font_tooltip")).clicked();
        }
        let mut field = egui::TextEdit::singleline(text).margin(theme::FIELD_MARGIN).desired_width(f32::INFINITY);
        if font {
            field = field.hint_text(projekt_i18n::t!("param.path.builtin_font"));
        }
        let changed = ui.add(field).changed();
        if reset {
            text.clear();
        }
        changed || reset
    })
    .inner
}

/// Colour swatch of a parameter, the width of the value column, outlined so that a black or an
/// empty colour stays visible on the panel.
fn swatch(ui: &mut egui::Ui, value: &mut [f32; 4]) -> bool {
    let r = ui
        .scope(|ui| {
            ui.spacing_mut().interact_size = vec2(theme::PARAM_VALUE_WIDTH, theme::CONTROL_HEIGHT);
            ui.color_edit_button_rgba_unmultiplied(value)
        })
        .inner;
    ui.painter().rect_stroke(r.rect, egui::CornerRadius::same(theme::RADIUS_SMALL), theme::stroke(theme::STROKE, theme::BORDER_NODE), egui::StrokeKind::Inside);
    r.changed()
}

/// Line of a setting: a control `control_width` wide, then the actions, both centred on the line.
fn control_line<R>(ui: &mut egui::Ui, enabled: bool, actions: &mut Actions<'_>, control: impl FnOnce(&mut egui::Ui, f32) -> R) -> R {
    let width = (ui.available_width() - actions.width()).max(theme::SPACE_2XL * 2.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::PARAM_GAP;
        let r = ui
            .allocate_ui_with_layout(vec2(width, theme::CONTROL_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(width);
                ui.spacing_mut().item_spacing.x = theme::PARAM_GAP;
                ui.add_enabled_ui(enabled, |ui| control(ui, width)).inner
            })
            .inner;
        actions.show(ui);
        r
    })
    .inner
}

/// Second line of a setting (a field under its list): a control as wide as the one above, then
/// empty slots in place of the actions, so that both right edges line up.
fn field_line<R>(ui: &mut egui::Ui, actions: &Actions<'_>, control: impl FnOnce(&mut egui::Ui, f32) -> R) -> R {
    let width = (ui.available_width() - actions.width()).max(theme::SPACE_2XL * 2.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::PARAM_GAP;
        let r = ui
            .allocate_ui_with_layout(vec2(width, theme::CONTROL_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(width);
                control(ui, width)
            })
            .inner;
        for _ in 0..actions.count {
            theme::param_action_slot(ui);
        }
        r
    })
    .inner
}

/// Label line of a setting whose control has no line of its own (a table, a curve): the label,
/// then the actions at the end of the line.
fn label_line(ui: &mut egui::Ui, label: &str, modulated: bool, full: f32, actions: &mut Actions<'_>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::PARAM_GAP;
        label_param(ui, label, modulated, (full - theme::PARAM_GAP).max(0.0));
        actions.show(ui);
    });
}

/// A setting on one line: its label, its value in the value column, then its actions; its
/// status (binding) below.
fn inline_line(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
    full: f32,
    actions: &mut Actions<'_>,
    status: &mut dyn FnMut(&mut egui::Ui),
    value: &mut dyn FnMut(&mut egui::Ui) -> bool,
) -> bool {
    let changed = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::PARAM_GAP;
            label_param(ui, label, !enabled, full - theme::PARAM_VALUE_WIDTH - theme::PARAM_GAP);
            let changed = ui.add_enabled_ui(enabled, |ui| value(ui)).inner;
            actions.show(ui);
            changed
        })
        .inner;
    status(ui);
    changed
}

/// What surrounds the control of a setting (see [`widget_param`]).
struct Row<'a, 'b> {
    /// False when something else gives the value (its own value is then not edited).
    enabled: bool,
    actions: &'a mut Actions<'b>,
    /// Drawn under the label line (the binding of the setting).
    status: &'a mut dyn FnMut(&mut egui::Ui),
    /// Becomes true if the user asks for the "Browse..." dialog (paths).
    browse: &'a mut bool,
    /// Expressions of the setting, with what their fields need. `None`: several nodes.
    typing: Option<(&'a mut ExpressionTyping, &'a mut expression_field::Drafts, &'a [expression_field::Source])>,
}

/// True if the button of the setting offers an expression though no channel can drive it: a
/// check box, a list, a plain text. A path, a code or the keys of a curve have their own editor.
fn offers_expression(def: &projekt_graph::NodeKindDef, p: &ParamDef) -> bool {
    let own_editor = p.path.is_some()
        || matches!(p.id.as_str(), "keys" | "code")
        || def.id == "audio.analysis" && p.id == "device"
        || crate::export_window::has_button(&def.id, &p.id)
        || crate::share_input::has_list(&def.id, &p.id)
        || crate::camera_input::has_list(&def.id, &p.id);
    expression_field::accepts(def, p) && !own_editor && (matches!(p.type_, ParamKind::Bool | ParamKind::Text) || !p.choices.is_empty())
}

/// Expressions of one setting while its row is drawn, and what the user did with them.
struct ExpressionTyping {
    node: NodeId,
    /// Expression of the whole setting: it takes the place of the control.
    whole: Option<expression_field::KeyView>,
    components: Vec<expression_field::KeyView>,
    /// Current value of the setting, when an expression computes some of it.
    live: Option<ParamValue>,
    /// Expression started with `=`: component of the field, and what follows the sign.
    started: Option<(Option<usize>, String)>,
    ended: Vec<(String, expression_field::End)>,
}

impl ExpressionTyping {
    fn new(g: &Graph, engine: &Engine, drafts: &expression_field::Drafts, node: NodeId, p: &ParamDef, entered: &ParamValue) -> Self {
        let mut views = drafts.views(g, engine, node, p);
        let live = (!views.is_empty()).then(|| engine.bound_value(node, &p.id).unwrap_or(entered).clone());
        let whole = views.first().is_some_and(|v| v.component.is_none()).then(|| views.remove(0));
        Self { node, whole, components: views, live, started: None, ended: Vec::new() }
    }

    /// True if only components of a vector are computed: the others are still entered.
    fn partial(&self, p: &ParamDef) -> bool {
        matches!(p.type_, ParamKind::Vec2 | ParamKind::Vec3) && self.whole.is_none() && !self.components.is_empty()
    }

    /// Value the control shows: the current one for a colour with a computed component (its
    /// swatch is not edited then); a vector shows it field by field.
    fn shown<'a>(&'a self, p: &ParamDef, entered: &'a ParamValue) -> &'a ParamValue {
        match &self.live {
            Some(live) if p.type_ == ParamKind::Color => live,
            _ => entered,
        }
    }

    /// Row of a setting computed as a whole: its label and its current value, then the field of
    /// the expression across the control width, then the error.
    #[allow(clippy::too_many_arguments)]
    fn whole_row(
        &mut self,
        ui: &mut egui::Ui,
        drafts: &mut expression_field::Drafts,
        p: &ParamDef,
        view: &expression_field::KeyView,
        sources: &[expression_field::Source],
        actions: &mut Actions<'_>,
        status: &mut dyn FnMut(&mut egui::Ui),
    ) {
        let full = (ui.available_width() - actions.width()).max(theme::SPACE_2XL * 2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::PARAM_GAP;
            let value = self.live.as_ref();
            let text = value.map(|v| computed_value(p, v)).unwrap_or_default();
            let font = egui::FontId::monospace(theme::TEXT_MONO);
            let measured = ui.fonts_mut(|f| f.layout_no_wrap(text.clone(), font, theme::TEXT).size().x);
            // A swatch keeps the value column; a text leaves its room to the label.
            let width = match value {
                Some(ParamValue::Color(_)) => theme::PARAM_VALUE_WIDTH,
                _ => measured.ceil().clamp(theme::PARAM_COMPONENT_VALUE, (full * 0.6).max(theme::PARAM_VALUE_WIDTH)),
            };
            label_param(ui, &p.label, view.committed.is_some() && view.problem.is_none(), full - width - theme::PARAM_GAP);
            if let Some(ParamValue::Color(c)) = value {
                ui.add_enabled_ui(false, |ui| swatch(ui, &mut c.clone()));
            } else {
                value_text(ui, &text, width);
            }
        });
        status(ui);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = theme::PARAM_GAP;
            self.field(ui, drafts, view, sources, full);
            actions.show(ui);
        });
        problem_line(ui, drafts.text(self.node, view), view, 0.0, full);
        // Components with their own expression win over the whole one.
        self.component_rows(ui, drafts, p, sources, full);
        ui.add_space(theme::PARAM_ROW_GAP);
    }

    /// Lines of the computed components of a colour or a vector: letter, field, and for a colour
    /// the current value (a vector shows it in the field of the component).
    fn component_rows(&mut self, ui: &mut egui::Ui, drafts: &mut expression_field::Drafts, p: &ParamDef, sources: &[expression_field::Source], full: f32) {
        for view in self.components.clone() {
            let Some((i, letter)) = view.component else { continue };
            let value = self.live.as_ref().filter(|_| p.type_ == ParamKind::Color).and_then(|v| binding::component(v, i));
            let beside = if value.is_some() { theme::PARAM_COMPONENT_VALUE + theme::PARAM_GAP } else { 0.0 };
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.allocate_ui_with_layout(vec2(theme::PARAM_LETTER, theme::CONTROL_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_width(theme::PARAM_LETTER);
                    ui.label(egui::RichText::new(letter).color(theme::TEXT_SOFT));
                });
                self.field(ui, drafts, &view, sources, full - theme::PARAM_LETTER - beside);
                if let Some(v) = value {
                    ui.add_space(theme::PARAM_GAP);
                    value_text(ui, &theme::format_value(v), theme::PARAM_COMPONENT_VALUE);
                }
            });
            problem_line(ui, drafts.text(self.node, &view), &view, theme::PARAM_LETTER, full - theme::PARAM_LETTER);
        }
    }

    fn field(&mut self, ui: &mut egui::Ui, drafts: &mut expression_field::Drafts, view: &expression_field::KeyView, sources: &[expression_field::Source], width: f32) {
        ui.allocate_ui_with_layout(vec2(width, theme::CONTROL_HEIGHT), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(width);
            if let Some(end) = drafts.field(ui, self.node, view, sources) {
                self.ended.push((view.key.clone(), end));
            }
        });
    }

    /// Carries what was typed in the row over to the graph, and opens the field of the expression
    /// started with `=`.
    fn finish(self, ctx: &egui::Context, drafts: &mut expression_field::Drafts, h: &mut projekt_graph::History, node: NodeId, p: &ParamDef, expressible: bool) {
        for (key, end) in self.ended {
            drafts.finish(h, node, &key, end);
        }
        if let Some((component, text)) = self.started.filter(|_| expressible) {
            let key = match component {
                Some(i) => expression_field::component_keys(p).get(i).map(|(key, _)| key.clone()),
                None => Some(p.id.clone()),
            };
            if let Some(key) = key {
                drafts.open(ctx, node, &key, text, true);
                ctx.request_repaint();
            }
        }
    }
}

/// Current value of a setting computed as a whole, with its unit; a list shows its choice.
fn computed_value(p: &ParamDef, v: &ParamValue) -> String {
    match v {
        ParamValue::Int(i) if !p.choices.is_empty() => usize::try_from(*i).ok().and_then(|i| p.choices.get(i).cloned()).unwrap_or_else(|| i.to_string()),
        // Always the same decimals: the text would jump while the value moves.
        ParamValue::Float(x) => format!("{x:.MIN_DECIMALS$}{}", unit_suffix(p.unit.as_deref())),
        ParamValue::Int(i) => format!("{i}{}", unit_suffix(p.unit.as_deref())),
        _ => binding::whole_text(v),
    }
}

/// Value that is read, not edited: code font, against the right edge of `width`.
fn value_text(ui: &mut egui::Ui, text: &str, width: f32) {
    ui.allocate_ui_with_layout(vec2(width, theme::CONTROL_HEIGHT), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.set_min_width(width);
        ui.add(egui::Label::new(egui::RichText::new(text).size(theme::TEXT_MONO).monospace().color(theme::TEXT)).truncate());
    });
}

/// Error of an expression under its field, `indent` from the left.
fn problem_line(ui: &mut egui::Ui, text: &str, view: &expression_field::KeyView, indent: f32, width: f32) {
    let Some(problem) = &view.problem else { return };
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(indent);
        ui.allocate_ui_with_layout(vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(width);
            ui.add(egui::Label::new(egui::RichText::new(problem.describe(text)).small().color(theme::ERROR_TEXT)).wrap());
        });
    });
}

/// Control of a parameter on the form grid of the panel (see `theme::PARAM_VALUE_WIDTH`):
/// - slider settings (a number with a range): the label line, then the slider and the value
///   column, then the actions;
/// - a number without range, a colour: the label and the value (or the swatch) on one line;
/// - a check box: one line; a list, fields, a path: the label line, then the control across the
///   control width.
///
/// The expressions of the components of a colour or a vector come last, one line each.
fn widget_param(ui: &mut egui::Ui, p: &ParamDef, current: &ParamValue, row: &mut Row<'_, '_>) -> Option<ParamValue> {
    let Row { enabled, actions, status, browse, typing } = row;
    let enabled = *enabled;
    let formula = Formula::default();
    let partial = typing.as_ref().is_some_and(|(t, _, _)| t.partial(p));
    let suffix = unit_suffix(p.unit.as_deref());
    let range = p.min.zip(p.max);
    let modulated = !enabled;
    let full = (ui.available_width() - actions.width()).max(theme::SPACE_2XL * 2.0);
    let result = match current {
        ParamValue::Float(v) => {
            let mut x = *v;
            let changed = match range {
                // Slider for the coarse setting, precise field in the value column.
                Some((a, b)) => {
                    label_param(ui, &p.label, modulated, full);
                    status(ui);
                    control_line(ui, enabled, actions, |ui, width| {
                        ui.spacing_mut().slider_width = width - theme::PARAM_VALUE_WIDTH - theme::PARAM_GAP;
                        let slider = ui.add(egui::Slider::new(&mut x, a..=b).show_value(false)).changed();
                        let field = ui.add_sized([theme::PARAM_VALUE_WIDTH, theme::CONTROL_HEIGHT], drag_float(&mut x, range, &formula).suffix(suffix.as_str())).changed();
                        field || slider
                    })
                }
                None => inline_line(ui, &p.label, enabled, full, actions, status, &mut |ui| ui.add_sized([theme::PARAM_VALUE_WIDTH, theme::CONTROL_HEIGHT], drag_float(&mut x, None, &formula).suffix(suffix.as_str())).changed()),
            };
            changed.then_some(ParamValue::Float(x))
        }
        ParamValue::Int(v) if !p.choices.is_empty() => {
            let mut x = *v;
            let text = |i: i32| p.choices.get(i as usize).cloned().unwrap_or_else(|| i.to_string());
            let mut change = false;
            label_param(ui, &p.label, modulated, full);
            status(ui);
            control_line(ui, enabled, actions, |ui, width| {
                egui::ComboBox::from_id_salt(("choice", &p.id)).selected_text(text(x)).width(width).show_ui(ui, |ui| {
                    for (i, label) in p.choices.iter().enumerate() {
                        change |= ui.selectable_value(&mut x, i as i32, label).changed();
                    }
                });
            });
            change.then_some(ParamValue::Int(x))
        }
        ParamValue::Int(v) => {
            let mut x = *v;
            let changed = match range {
                Some((a, b)) => {
                    label_param(ui, &p.label, modulated, full);
                    status(ui);
                    control_line(ui, enabled, actions, |ui, width| {
                        ui.spacing_mut().slider_width = width - theme::PARAM_VALUE_WIDTH - theme::PARAM_GAP;
                        let slider = ui.add(egui::Slider::new(&mut x, a as i32..=b as i32).show_value(false)).changed();
                        let field = ui
                            .add_sized([theme::PARAM_VALUE_WIDTH, theme::CONTROL_HEIGHT], egui::DragValue::new(&mut x).range(a as i32..=b as i32).custom_parser(|t| number_or_formula(t, &formula)).clip_text(true).suffix(suffix.as_str()))
                            .changed();
                        field || slider
                    })
                }
                None => inline_line(ui, &p.label, enabled, full, actions, status, &mut |ui| ui.add_sized([theme::PARAM_VALUE_WIDTH, theme::CONTROL_HEIGHT], egui::DragValue::new(&mut x).custom_parser(|t| number_or_formula(t, &formula)).clip_text(true).suffix(suffix.as_str())).changed()),
            };
            changed.then_some(ParamValue::Int(x))
        }
        ParamValue::Bool(v) => {
            let mut x = *v;
            let changed = control_line(ui, enabled, actions, |ui, _| ui.checkbox(&mut x, &p.label).changed());
            status(ui);
            changed.then_some(ParamValue::Bool(x))
        }
        ParamValue::Vec2(v) => {
            let mut x = *v;
            label_param(ui, &p.label, modulated || partial, full);
            status(ui);
            control_line(ui, enabled, actions, |ui, width| fields_vector(ui, &mut x, range, width, typing.as_mut().map(|t| &mut *t.0))).then_some(ParamValue::Vec2(x))
        }
        ParamValue::Vec3(v) => {
            let mut x = *v;
            label_param(ui, &p.label, modulated || partial, full);
            status(ui);
            control_line(ui, enabled, actions, |ui, width| fields_vector(ui, &mut x, range, width, typing.as_mut().map(|t| &mut *t.0))).then_some(ParamValue::Vec3(x))
        }
        ParamValue::Color(v) => {
            let mut x = *v;
            inline_line(ui, &p.label, enabled, full, actions, status, &mut |ui| swatch(ui, &mut x)).then_some(ParamValue::Color(x))
        }
        ParamValue::Points(v) => {
            label_line(ui, &p.label, modulated, full, actions);
            status(ui);
            ui.add_enabled_ui(enabled, |ui| field_points(ui, p, v, range, full)).inner
        }
        ParamValue::Text(t) => {
            let mut x = t.clone();
            if p.path.is_none() && p.id == "keys" {
                label_line(ui, &p.label, modulated, full, actions);
            } else {
                label_param(ui, &p.label, modulated, full);
            }
            status(ui);
            if p.path.is_some() {
                control_line(ui, enabled, actions, |ui, width| field_path(ui, p, &mut x, browse, width)).then_some(ParamValue::Text(x))
            } else if p.multiline {
                control_line(ui, enabled, actions, |ui, _| {
                    // Scrolls past a few lines: a long table must not push the other settings away.
                    egui::ScrollArea::vertical()
                        .id_salt(("multiline", &p.id))
                        .max_height(theme::CONTROL_HEIGHT * 8.0)
                        .show(ui, |ui| {
                            ui.add(egui::TextEdit::multiline(&mut x).desired_rows(4).desired_width(f32::INFINITY).margin(theme::FIELD_MARGIN).code_editor()).changed()
                        })
                        .inner
                })
                .then_some(ParamValue::Text(x))
            } else if p.id == "keys" {
                // Keys of `channels.keyframes`: JSON text and its small curve editor.
                let change = ui
                    .add_enabled_ui(enabled, |ui| {
                        ui.set_max_width(full);
                        let mut change = ui.add(egui::TextEdit::multiline(&mut x).desired_rows(3).desired_width(f32::INFINITY).code_editor()).changed();
                        change |= crate::keyframes_editor::show(ui, &mut x);
                        change
                    })
                    .inner;
                change.then_some(ParamValue::Text(x))
            } else {
                control_line(ui, enabled, actions, |ui, _| {
                    // An infinite desired width fills the control; a finite one would be widened by
                    // the field margins and make the panel grow on every frame.
                    ui.add(egui::TextEdit::singleline(&mut x).margin(theme::FIELD_MARGIN).desired_width(f32::INFINITY)).changed()
                })
                .then_some(ParamValue::Text(x))
            }
        }
    };
    if let Some((typing, drafts, sources)) = typing {
        if let Some(text) = formula.into_inner() {
            typing.started = Some((None, text));
        }
        typing.component_rows(ui, drafts, p, sources, full);
    }
    ui.add_space(theme::PARAM_ROW_GAP);
    result
}

/// Help under the "Audio source" list: the external sound card case.
fn help_source_audio() -> String {
    format!("{}\n\n{}", projekt_i18n::t!("param.audio.device.tooltip"), projekt_i18n::t!("param.audio.device.asio_help"))
}

/// Choice made in the "Audio source" list of an `audio.analysis`.
enum ChoiceAudio {
    /// Device: an output (sound played by the machine) or an input; `""`: default input.
    Device(String),
    /// File mode (set afterwards with "Browse...").
    File,
    /// Ableton source: the analysis of Projekt Link FX on this slot.
    Link(u8),
}

/// Current source of an `audio.analysis` for its list: file, Ableton slot, or else the device.
#[derive(Clone, Copy)]
struct SourceMode {
    file: bool,
    link: Option<u8>,
}

impl SourceMode {
    fn device(self) -> bool {
        !self.file && self.link.is_none()
    }
}

/// Entry of the "Audio source" list designated by the stored value `current`: the name itself
/// if it is offered, otherwise the equivalent entry of an old name ("xxx.monitor" becomes
/// "output: <description>", see `equivalent`). `None`: unknown name, shown as "(indisponible)".
fn input_source(current: &str, list: &[(String, DeviceKind)], equivalent: impl Fn(&str) -> Option<String>) -> Option<String> {
    if list.iter().any(|(name, _)| name == current) {
        return Some(current.to_string());
    }
    equivalent(current).filter(|name| list.iter().any(|(propose, _)| propose == name))
}

/// Entries of the "Audio source" list grouped: (outputs, inputs), each in list order.
/// The system output, first, is part of the outputs.
fn groups_source(list: &[(String, DeviceKind)]) -> (Vec<&str>, Vec<&str>) {
    let outputs = list.iter().filter(|(_, g)| *g != DeviceKind::Input).map(|(name, _)| name.as_str()).collect();
    let inputs = list.iter().filter(|(_, g)| *g == DeviceKind::Input).map(|(name, _)| name.as_str()).collect();
    (outputs, inputs)
}

/// Entries of the Ableton group: the slots seen (`seen`, with their text) and the current slot
/// of the node if it is not seen (marked waiting), in slot order.
fn entries_ableton(seen: &[(u8, String)], current: Option<u8>) -> Vec<(u8, String)> {
    let mut entries = seen.to_vec();
    if let Some(slot) = current
        && !entries.iter().any(|(n, _)| *n == slot)
    {
        entries.push((slot, projekt_i18n::t!("audio.source.ableton_slot_waiting", slot = slot)));
        entries.sort_by_key(|(n, _)| *n);
    }
    entries
}

/// "Audio source" list of an `audio.analysis`, grouped: the sound played by the machine (outputs),
/// the inputs (microphone, sound card), Ableton (the slots of Projekt Link FX, `ableton`), then
/// the File mode. An old monitor name is shown as the output it designates; a truly unknown name
/// stays selected, marked "unavailable". Returns the choice made on this frame, if any.
fn choice_source_audio(
    ui: &mut egui::Ui,
    node: NodeId,
    current: &str,
    mode: SourceMode,
    list: &[(String, DeviceKind)],
    ableton: &[(u8, String)],
    width: f32,
) -> (Option<ChoiceAudio>, Rect) {
    let file = mode.file;
    let input_default = projekt_i18n::t!("param.audio.device.default_input");
    let input = input_source(current, list, projekt_audio::display_name);
    let known = current.is_empty() || input.is_some();
    let slots = entries_ableton(ableton, mode.link);
    let text = if file {
        projekt_i18n::t!("param.audio.source.file.label")
    } else if let Some(slot) = mode.link {
        slots.iter().find(|(n, _)| *n == slot).map(|(_, t)| t.clone()).unwrap_or_default()
    } else if current.is_empty() {
        input_default.clone()
    } else if let Some(name) = &input {
        crate::audio_diagnostics::device_label(name)
    } else {
        projekt_i18n::t!("param.audio.device.unavailable", current = current)
    };
    // List entry that designates the value (old name included): the only one selected.
    let designated = input.as_deref().filter(|_| mode.device());
    let (outputs, inputs) = groups_source(list);
    let mut chosen = None;
    let list_displayed = egui::ComboBox::from_id_salt(("device", node.0)).selected_text(text).width(width).show_ui(ui, |ui| {
        ui.label(egui::RichText::new(projekt_i18n::t!("param.audio.source.output")).strong());
        for name in outputs {
            if ui.selectable_label(designated == Some(name), crate::audio_diagnostics::device_label(name)).clicked() {
                chosen = Some(ChoiceAudio::Device(name.to_string()));
            }
        }
        ui.separator();
        ui.label(egui::RichText::new(projekt_i18n::t!("param.audio.source.inputs")).strong());
        if ui.selectable_label(mode.device() && current.is_empty(), &input_default).clicked() {
            chosen = Some(ChoiceAudio::Device(String::new()));
        }
        for name in inputs {
            if ui.selectable_label(designated == Some(name), crate::audio_diagnostics::device_label(name)).clicked() {
                chosen = Some(ChoiceAudio::Device(name.to_string()));
            }
        }
        if !known {
            ui.separator();
            ui.label(egui::RichText::new(projekt_i18n::t!("param.audio.device.unavailable_label")).strong());
            ui.add_enabled(false, egui::Button::selectable(mode.device(), projekt_i18n::t!("param.audio.device.unavailable", current = current)));
        }
        ui.separator();
        let help = projekt_i18n::t!("audio.source.ableton_tooltip");
        ui.label(egui::RichText::new(projekt_i18n::t!("audio.source.ableton_group")).strong()).on_hover_text(&help);
        if slots.is_empty() {
            ui.weak(projekt_i18n::t!("audio.source.ableton_none"));
        }
        for (slot, label) in &slots {
            if ui.selectable_label(mode.link == Some(*slot), label).on_hover_text(&help).clicked() {
                chosen = Some(ChoiceAudio::Link(*slot));
            }
        }
        ui.separator();
        let help = projekt_i18n::t!("param.audio.source.file.tooltip");
        if ui.selectable_label(file, projekt_i18n::t!("param.audio.source.file.entry")).on_hover_text(help).clicked() {
            chosen = Some(ChoiceAudio::File);
        }
    });
    (chosen, list_displayed.response.rect)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_long_text_typed_in_a_numeric_field_does_not_widen_it() {
        let ctx = egui::Context::default();
        let formula = super::Formula::default();
        let width = crate::theme::PARAM_VALUE_WIDTH;
        let mut value = 0.1_f32;
        let mut seen = Vec::new();
        let mut id = None;
        // Shown, focused, then the whole formula typed within one frame.
        for events in [vec![], vec![], vec![egui::Event::Text("=ch(\"A channels node with a long name\", \"value\")".into())], vec![]] {
            let input = egui::RawInput { events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                if let Some(id) = id {
                    ui.memory_mut(|m| m.request_focus(id));
                }
                let r = ui.add_sized([width, crate::theme::CONTROL_HEIGHT], super::drag_float(&mut value, None, &formula));
                id = Some(r.id);
                seen.push((r.rect.width(), ui.min_rect().width()));
            });
            out.textures_delta.clear();
        }
        assert!(formula.borrow().is_some(), "the formula was typed in the field");
        assert!(seen.iter().all(|(field, ui)| *field <= width + 0.5 && *ui <= seen[0].1 + 0.5), "{seen:?}");
    }

    use super::*;
    use projekt_graph::History;

    #[test]
    fn numeric_fields_show_two_decimals_and_more_only_when_needed() {
        assert_eq!(decimals(1.0), 2);
        assert_eq!(decimals(180.0), 2);
        assert_eq!(decimals(0.6), 2);
        assert_eq!(decimals(0.125), 3);
        assert_eq!(decimals(0.0625), 4);
        assert_eq!(decimals(1.0 / 3.0), MAX_DECIMALS);
        // The precision of an f32 is not noise: 1000.1 stays at two decimals.
        assert_eq!(decimals(1000.1), MIN_DECIMALS);
        assert_eq!(decimals(250.5), MIN_DECIMALS);
        assert_eq!(decimals(12345.6), MIN_DECIMALS);
        assert_eq!(unit_suffix(Some("°")), "°");
        assert_eq!(unit_suffix(Some("Hz")), " Hz");
        assert_eq!(unit_suffix(None), "");
    }

    /// Runs `body` in one frame of a panel 300 points wide.
    fn in_panel<R>(body: impl FnOnce(&mut egui::Ui) -> R) -> R {
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(300.0, 600.0))), ..Default::default() };
        let mut body = Some(body);
        let mut out = None;
        let mut output = ctx.run_ui(input, |ui| out = body.take().map(|b| b(ui)));
        output.textures_delta.clear();
        out.unwrap()
    }

    #[test]
    fn points_and_keys_settings_get_their_actions() {
        for (id, value) in [("curve", ParamValue::Points(vec![[0.0, 0.0], [1.0, 1.0]])), ("keys", ParamValue::Text("[]".into()))] {
            let mut p = ParamDef::new(id, value.clone());
            p.label = "Réglage".into();
            let mut drawn = 0;
            let mut draw = |ui: &mut egui::Ui| {
                drawn += 1;
                theme::param_action_slot(ui);
            };
            let mut actions = Actions { count: 1, draw: &mut draw };
            in_panel(|ui| widget_param(ui, &p, &value, &mut Row { enabled: true, actions: &mut actions, status: &mut |_| {}, browse: &mut false, typing: None }));
            assert_eq!(drawn, 1, "{id}: the expose / hide action is drawn once");
        }
    }

    #[test]
    fn the_typing_field_under_a_list_ends_where_the_list_ends() {
        let (list, field, panel) = in_panel(|ui| {
            let mut draw = |ui: &mut egui::Ui| theme::param_action_slot(ui);
            let mut actions = Actions { count: 2, draw: &mut draw };
            let list = control_line(ui, true, &mut actions, |ui, width| ui.add_sized([width, theme::CONTROL_HEIGHT], egui::Button::new("liste")).rect);
            let field = field_line(ui, &actions, |ui, width| ui.add_sized([width, theme::CONTROL_HEIGHT], egui::Button::new("champ")).rect);
            (list, field, ui.max_rect())
        });
        assert!((list.right() - field.right()).abs() < 0.5, "{list:?} / {field:?}");
        assert!(list.right() + theme::param_actions_width(2) <= panel.right() + 0.5, "the line stays in the panel");
        assert!(field.top() >= list.bottom(), "the field is on its own line");
    }

    #[test]
    fn the_action_column_is_as_wide_as_its_buttons() {
        assert_eq!(theme::param_actions_width(0), 0.0);
        assert_eq!(theme::param_actions_width(2), 2.0 * (theme::PARAM_ACTION + theme::PARAM_GAP));
    }

    #[test]
    fn performance_view_locks_the_mapping_and_the_assistant() {
        // Mapping mode and the projectors assistant write the graph: refused while performing.
        assert!(!mapping_allowed(true));
        assert!(mapping_allowed(false));
        assert!(Act::Projectors(NodeId(0)).changes_structure());
        assert!(Act::Undo.changes_structure());
        assert!(!Act::Save.changes_structure());
    }

    fn add_color(h: &mut History, x: f32) -> NodeId {
        h.apply(Command::AddNode { kind: "texture.color".into(), position: [x, 0.0], name: None }).unwrap().created.unwrap()
    }

    #[test]
    fn creating_the_game_panel_is_the_named_exception_to_the_lock() {
        // The creation is allowed by name in the performance view, and it adds a panel only.
        assert!(!Act::CreateGamePanel.changes_structure());
        let mut h = History::new(projekt_graph::Graph::new());
        let command = crate::performance_view::game_panel_command(h.graph());
        assert!(matches!(command, Command::AddPanel { .. }));
        h.apply(command).unwrap();
        assert_eq!(h.graph().panels().len(), 1);
        assert_eq!(h.graph().nodes().count(), 0);
    }

    #[test]
    fn the_performance_view_refuses_every_structural_action() {
        let refused = [
            Act::New,
            Act::Undo,
            Act::Redo,
            Act::Group,
            Act::Ungroup,
            Act::Arrange,
            Act::Cut,
            Act::Paste,
            Act::Duplicate,
            Act::Wrap,
            Act::AddNode("texture.color".into()),
            Act::Resolution([1920, 1080]),
            Act::Projectors(NodeId(1)),
        ];
        for (i, act) in refused.iter().enumerate() {
            assert!(act.changes_structure(), "action {i} must be refused in the performance view");
        }
        let allowed = [Act::CreateGamePanel, Act::Save, Act::TogglePause, Act::Help, Act::Frame, Act::All];
        for (i, act) in allowed.iter().enumerate() {
            assert!(!act.changes_structure(), "action {i} must stay allowed in the performance view");
        }
    }

    #[test]
    fn ableton_entries_keep_the_current_slot_even_unseen() {
        let seen = vec![(2u8, "Ableton, slot 2".to_string()), (9, "Ableton, slot 9 : Basse".to_string())];
        assert_eq!(entries_ableton(&seen, None), seen);
        assert_eq!(entries_ableton(&seen, Some(9)), seen);
        let with_current = entries_ableton(&seen, Some(5));
        assert_eq!(with_current.iter().map(|(n, _)| *n).collect::<Vec<_>>(), vec![2, 5, 9]);
        assert_eq!(with_current[1].1, "Ableton, slot 5 (en attente du plugin)");
        assert_eq!(entries_ableton(&[], Some(1)).len(), 1);
    }

    /// Test list: system output, a specific output, an input and a second input.
    fn list_test() -> Vec<(String, DeviceKind)> {
        vec![
            ("Micro".to_string(), DeviceKind::Input),
            (projekt_audio::SYSTEM_OUTPUT.to_string(), DeviceKind::SystemOutput),
            ("output: Carte USB".to_string(), DeviceKind::LoopbackOutput),
            ("Carte son".to_string(), DeviceKind::Input),
        ]
    }

    /// Equivalent of an old monitor name, as `projekt_audio::display_name` does for
    /// a known output (here: a single one, "Carte USB").
    fn equivalent_test(name: &str) -> Option<String> {
        match name {
            "alsa_output.usb.monitor" => Some("output: Carte USB".into()),
            "@DEFAULT_MONITOR@" => Some(projekt_audio::SYSTEM_OUTPUT.into()),
            _ => None,
        }
    }

    #[test]
    fn list_groups_outputs_then_inputs() {
        let list = list_test();
        let (outputs, inputs) = groups_source(&list);
        assert_eq!(outputs, [projekt_audio::SYSTEM_OUTPUT, "output: Carte USB"]);
        assert_eq!(inputs, ["Micro", "Carte son"]);
    }

    #[test]
    fn old_monitor_name_is_recognized_as_its_output() {
        let list = list_test();
        assert_eq!(
            input_source("alsa_output.usb.monitor", &list, equivalent_test).as_deref(),
            Some("output: Carte USB"),
            "not \"(indisponible)\": the sound is captured"
        );
        assert_eq!(
            input_source("@DEFAULT_MONITOR@", &list, equivalent_test).as_deref(),
            Some(projekt_audio::SYSTEM_OUTPUT)
        );
        // A name already offered stays as is, without going through the equivalence.
        assert_eq!(input_source("Micro", &list, equivalent_test).as_deref(), Some("Micro"));
    }

    #[test]
    fn unknown_name_stays_unavailable() {
        let list = list_test();
        assert_eq!(input_source("Débranchée", &list, equivalent_test), None);
        assert_eq!(input_source("alsa_output.absent.monitor", &list, equivalent_test), None);
        // Known equivalent but absent from the current list: still unavailable.
        assert_eq!(input_source("alsa_output.usb.monitor", &list[..1], equivalent_test), None);
    }

    #[test]
    fn only_path_parameters_are_made_relative_to_the_project() {
        let param = |kind: &str, id: &str| registry().get(kind).and_then(|d| d.param(id)).unwrap();
        let folder = Some(Path::new("/projets/live"));
        let relative = |kind: &str, id: &str, text: &str, folder: Option<&Path>| {
            let mut v = ParamValue::Text(text.into());
            relativize_value(param(kind, id), &mut v, folder);
            v
        };
        let text = |s: &str| ParamValue::Text(s.into());
        assert_eq!(relative("texture.text", "font", "/projets/live/fonts/a.ttf", folder), text("fonts/a.ttf"));
        assert_eq!(relative("output.file", "folder", "/projets/live/renders", folder), text("renders"));
        assert_eq!(relative("output.file", "folder", "/autre/renders", folder), text("/autre/renders"));
        assert_eq!(relative("texture.text", "font", "/projets/live/a.ttf", None), text("/projets/live/a.ttf"));
        assert_eq!(relative("texture.text", "text", "/projets/live/a", folder), text("/projets/live/a"));
    }

    #[test]
    fn the_drag_speed_follows_the_range() {
        // -100 to 100: a tenth per point, a hundredth with Shift.
        assert!((drag_speed(Some((-100.0, 100.0))) - 0.1).abs() < 1e-9);
        assert!(drag_speed(Some((0.0, 1.0))) < 0.001);
        assert_eq!(drag_speed(Some((-100_000.0, 100_000.0))), 1.0);
        assert_eq!(drag_speed(None), 0.01);
    }

    #[test]
    fn visible_previews_follow_view_and_selection() {
        let mut h = History::new(Graph::new());
        let a = add_color(&mut h, 0.0);
        let b = add_color(&mut h, 5000.0);
        let g = h.graph();
        let view = Rect::from_min_size(pos2(-100.0, -100.0), vec2(1000.0, 1000.0));
        // Editor displayed: the node in view, and the selection even out of view.
        assert_eq!(choose_previews(g, None, &[b], true, Some(view)), vec![a, b]);
        // Editor not displayed: only the selection.
        assert_eq!(choose_previews(g, None, &[b], false, Some(view)), vec![b]);
        // No known area: all the nodes of the level.
        assert_eq!(choose_previews(g, None, &[], true, None), vec![a, b]);
        // Unknown id ignored, duplicates removed.
        assert_eq!(choose_previews(g, None, &[NodeId(9999), a, a], false, None), vec![a]);
    }

    #[test]
    fn up_and_go_to_node_target_the_right_level() {
        let mut h = History::new(Graph::new());
        let a = add_color(&mut h, 0.0);
        let b = add_color(&mut h, 300.0);
        h.apply(Command::Group { nodes: vec![a, b], name: None }).unwrap();
        let g = h.graph();
        let c = g.nodes().find(|n| g.is_component(n.id)).map(|n| n.id).expect("component");
        assert_eq!(g.parent_of(a), Some(c));
        // Up from the component: back to the root, the left component to select.
        assert_eq!(target_up(g, Some(c)), Some((None, c)));
        assert_eq!(target_up(g, None), None);
        // Go to a node of the component from the root: level change.
        assert_eq!(target_go_at_node(g, None, a), Some((Some(c), true)));
        // Already in the node's level: no change, only framing.
        assert_eq!(target_go_at_node(g, Some(c), b), Some((Some(c), false)));
        // Go to the component itself from the root: the root level, no change.
        assert_eq!(target_go_at_node(g, None, c), Some((None, false)));
        // Unknown node: nothing to do.
        assert_eq!(target_go_at_node(g, None, NodeId(9999)), None);
    }

    #[test]
    fn image_is_fitted_without_distortion() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 400.0));
        let r = adjust(area, 16.0 / 9.0);
        assert!((r.width() / r.height() - 16.0 / 9.0).abs() < 1e-3);
        assert_eq!(r.height(), 400.0);
        assert_eq!(r.center(), area.center());
        let high = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 1000.0));
        let r = adjust(high, 16.0 / 9.0);
        assert_eq!(r.width(), 400.0);
        assert!((r.width() / r.height() - 16.0 / 9.0).abs() < 1e-3);
    }
}
