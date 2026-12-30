//! What must never be lost when the window closes, when the project is replaced or when the
//! application stops: tested on the real application, without a window (skipped without a GPU).

use std::sync::{OnceLock, mpsc};

use projekt_graph::History;

use super::*;

struct Bench {
    app: App,
    ctx: egui::Context,
    frame: eframe::Frame,
    folder: PathBuf,
}

/// The render state of the tests. Without a GPU, a test is skipped with a message when
/// `PROJEKT_NO_GPU=1` (the convention of the project); otherwise it fails, since these guarantees
/// must not be validated without being tested.
fn render_state() -> Option<RenderState> {
    static STATE: OnceLock<Option<RenderState>> = OnceLock::new();
    let state = STATE
        .get_or_init(|| {
            let config = gpu::configuration_eframe();
            tokio::runtime::Runtime::new().expect("runtime").block_on(async {
                let instance = config.wgpu_setup.new_instance().await;
                RenderState::create(&config, &instance, None, Default::default()).await.ok()
            })
        })
        .clone();
    if state.is_none() {
        if std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") {
            eprintln!("test skipped (PROJEKT_NO_GPU=1): no GPU adapter");
        } else {
            panic!("no GPU adapter; set PROJEKT_NO_GPU=1 to skip the closing tests");
        }
    }
    state
}

fn add_color(p: &mut Project) {
    p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
}

fn nodes(file: &Path) -> usize {
    Project::open(file).unwrap().history.graph().nodes().count()
}

impl Bench {
    /// `main.projekt`, whose scene table holds `intro.projekt` (one shader) and `finale.projekt`.
    fn new(name: &str) -> Option<Self> {
        let folder = std::env::temp_dir().join(format!("projekt-closing-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let mut history = History::new(Graph::new());
        let ableton = Ableton { scenes: vec!["intro.projekt".into(), "finale.projekt".into()], ..Default::default() };
        history.apply(Command::SetAbleton { ableton }).unwrap();
        Project::from_graph(history.graph().clone(), None).save_under(&folder.join("main.projekt")).unwrap();
        let mut scene = Project::empty();
        scene.history.apply(Command::AddNode { kind: "texture.shader".into(), position: [0.0, 0.0], name: None }).unwrap();
        scene.save_under(&folder.join("intro.projekt")).unwrap();
        Project::empty().save_under(&folder.join("finale.projekt")).unwrap();
        Project::empty().save_under(&folder.join("other.projekt")).unwrap();
        Self::launch(folder)
    }

    /// The application started on `main.projekt`, on the configuration of the test.
    fn launch(folder: PathBuf) -> Option<Self> {
        let rs = render_state()?;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let config = Configuration::at(folder.join("config"));
        let link = Err(std::io::Error::other("no link in the tests"));
        let app = App::with_config(rs, config, Some(folder.join("main.projekt")), false, true, link, ctx.clone());
        Some(Self { app, ctx, frame: eframe::Frame::_new_kittest(), folder })
    }

    fn file(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    /// One frame; `close`: the user clicks the close button. Returns the commands to the window.
    fn frame(&mut self, close: bool) -> Vec<egui::ViewportCommand> {
        let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))), focused: true, ..Default::default() };
        let window = input.viewports.entry(ViewportId::ROOT).or_default();
        window.native_pixels_per_point = Some(1.0);
        if close {
            window.events.push(egui::ViewportEvent::Close);
        }
        let mut output = self.ctx.run_ui(input, |ui| {
            eframe::App::logic(&mut self.app, ui.ctx(), &mut self.frame);
            eframe::App::ui(&mut self.app, ui, &mut self.frame);
        });
        output.textures_delta.clear();
        output.viewport_output.remove(&ViewportId::ROOT).map(|v| v.commands).unwrap_or_default()
    }

    /// Clicks the close button: true if the window closes.
    fn close(&mut self) -> bool {
        !self.frame(true).contains(&egui::ViewportCommand::CancelClose)
    }

    fn load_scene(&mut self, number: i32) {
        let (table, folder) = (self.app.main().history.graph().ableton().clone(), self.folder.clone());
        let effect = self.app.remote.process(Control::Scene(number), &table, Some(&folder), false).expect("scene accepted");
        self.app.run_effect(effect);
        let start = Instant::now();
        while self.app.loading_scene.is_some() {
            assert!(start.elapsed() < Duration::from_secs(20), "scene never read");
            self.app.receive_scene();
        }
        assert!(self.app.main.is_some(), "{}", self.app.remote.message);
    }

    /// Code typed in the window of the shader of the scene, not sent to the graph yet.
    fn type_code(&mut self, code: &str) -> NodeId {
        let n = self.app.project.history.graph().nodes().find(|n| n.kind == "texture.shader").unwrap().id;
        self.app.code_windows.open(&self.ctx, &self.app.project.history, n);
        self.app.code_windows.type_pending(&mut self.app.project.history, n, code);
        n
    }

    /// Text typed in the window of a new note, saved empty with the open document, not applied.
    fn type_note(&mut self, text: &str) {
        self.app.add_comment(CommentKind::Note, Pos2::ZERO);
        self.app.save_open_documents().unwrap();
        self.app.comments.edit(self.app.project.history.graph().comments().next().unwrap());
        self.app.comments.edit.as_mut().unwrap().text = text.into();
    }

    /// Draft files only: the folder also holds the lock of each run.
    fn drafts(&self) -> usize {
        std::fs::read_dir(self.file("config/scene-drafts"))
            .map_or(0, |d| d.filter(|e| e.as_ref().is_ok_and(|e| e.path().extension().is_some_and(|x| x == "json"))).count())
    }

    fn end(self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn code_of(p: &Project, n: NodeId) -> Option<ParamValue> {
    p.history.graph().node(n).and_then(|x| x.params.get("code").cloned())
}

fn note_of(p: &Project) -> String {
    p.history.graph().comments().next().unwrap().text.clone()
}

#[test]
fn closing_without_changes_asks_nothing() {
    let Some(mut b) = Bench::new("clean") else { return };
    b.load_scene(1);
    assert!(b.close());
    assert!(b.app.confirmation.is_none());
    b.end();
}

#[test]
fn closing_with_a_modified_scene_asks_and_cancel_keeps_everything() {
    let Some(mut b) = Bench::new("cancel") else { return };
    b.load_scene(1);
    add_color(&mut b.app.project);
    assert!(!b.close(), "the window stays open");
    let documents = b.app.unsaved_documents();
    assert_eq!(documents.len(), 1, "{documents:?}");
    assert!(documents[0].contains("intro.projekt"), "{documents:?}");
    assert!(!b.close(), "asked again, still open");
    b.app.answer_confirmation(Answer::Cancel);
    assert!(!b.frame(false).contains(&egui::ViewportCommand::Close));
    assert!(b.app.project.modified() && b.app.main.is_some());
    assert_eq!(b.app.project.history.graph().nodes().count(), 2);
    assert_eq!(nodes(&b.file("intro.projekt")), 1, "nothing written");
    add_color(b.app.main_mut());
    assert_eq!(b.app.unsaved_documents().len(), 2, "both documents are named");
    b.end();
}

#[test]
fn closing_keeps_the_question_already_on_screen() {
    let Some(mut b) = Bench::new("pending-question") else { return };
    add_color(&mut b.app.project);
    let other = b.file("other.projekt");
    b.app.request_replacement(Replacement::Open(other.clone()));
    assert!(!b.close(), "the window stays open");
    assert!(matches!(&b.app.confirmation, Some(Replacement::Open(p)) if *p == other));
    b.app.answer_confirmation(Answer::Discard);
    assert_eq!(b.app.project.path.as_deref(), Some(other.as_path()));
    assert!(!b.app.quitting);
    b.end();
}

#[test]
fn a_recording_cut_by_the_closing_is_told_once_at_the_next_start() {
    let Some(b) = Bench::new("cut-recording") else { return };
    let recording = b.file("live.mp4");
    b.app.config.remember_unfinished_recordings(std::slice::from_ref(&recording));
    let told = |b: &Bench| b.app.toasts.list().iter().any(|t| t.level == Level::Warning && t.text.contains(&recording.display().to_string()));
    let folder = b.folder.clone();
    drop(b);
    let b = Bench::launch(folder.clone()).unwrap();
    assert!(told(&b));
    drop(b);
    let b = Bench::launch(folder).unwrap();
    assert!(!told(&b), "once");
    b.end();
}

#[test]
fn closing_saves_the_scene_then_closes() {
    let Some(mut b) = Bench::new("save") else { return };
    b.load_scene(1);
    add_color(&mut b.app.project);
    assert!(!b.close());
    b.app.answer_confirmation(Answer::Save);
    assert!(b.frame(false).contains(&egui::ViewportCommand::Close));
    assert!(b.close(), "no second question");
    eframe::App::on_exit(&mut b.app);
    assert_eq!(nodes(&b.file("intro.projekt")), 2);
    assert_eq!(b.drafts(), 0);
    b.end();
}

#[test]
fn closing_without_saving_leaves_the_scene_file_and_no_draft() {
    let Some(mut b) = Bench::new("discard") else { return };
    b.load_scene(1);
    add_color(&mut b.app.project);
    b.app.back_up_scene(true);
    assert_eq!(b.drafts(), 1);
    assert!(!b.close());
    b.app.answer_confirmation(Answer::Discard);
    assert!(b.close());
    eframe::App::on_exit(&mut b.app);
    assert_eq!(nodes(&b.file("intro.projekt")), 1);
    assert_eq!(b.drafts(), 0, "given up by choice");
    b.end();
}

#[test]
fn a_failed_save_keeps_the_window_open_with_the_error() {
    let Some(mut b) = Bench::new("failure") else { return };
    b.load_scene(1);
    add_color(&mut b.app.project);
    assert!(!b.close());
    // A folder in place of the file makes the write fail.
    std::fs::remove_file(b.file("intro.projekt")).unwrap();
    std::fs::create_dir(b.file("intro.projekt")).unwrap();
    b.app.answer_confirmation(Answer::Save);
    assert!(!b.frame(false).contains(&egui::ViewportCommand::Close));
    assert!(matches!(b.app.confirmation, Some(Replacement::Close)), "asked again");
    assert!(b.app.confirmation_error.is_some());
    assert!(b.app.project.modified());
    b.end();
}

#[test]
fn closing_a_project_without_a_file_goes_through_save_as() {
    let Some(mut b) = Bench::new("untitled") else { return };
    b.app.replace_project(Project::empty());
    add_color(&mut b.app.project);
    assert!(!b.close());
    b.app.confirmation = None;
    // The path chosen in the explorer (not opened here), then the closing resumes.
    let path = b.file("new.projekt");
    b.app.save_then(&path, Some(Replacement::Close));
    assert!(b.frame(false).contains(&egui::ViewportCommand::Close));
    assert_eq!(nodes(&path), 1);
    b.end();
}

#[test]
fn code_typed_just_before_closing_is_an_unsaved_change() {
    let Some(mut b) = Bench::new("typing") else { return };
    b.load_scene(1);
    let n = b.type_code("// last text");
    assert!(!b.close());
    b.app.answer_confirmation(Answer::Save);
    assert_eq!(code_of(&Project::open(&b.file("intro.projekt")).unwrap(), n), Some(ParamValue::Text("// last text".into())));
    b.end();
}

#[test]
fn a_decided_restart_is_never_held_back_and_keeps_the_scene() {
    let Some(mut b) = Bench::new("restart") else { return };
    b.load_scene(1);
    add_color(&mut b.app.project);
    // What `restart_after_install` does before asking the window to close.
    b.app.quitting = true;
    assert!(b.close());
    eframe::App::on_exit(&mut b.app);
    assert_eq!(b.drafts(), 1);
    let folder = b.folder.clone();
    drop(b);

    let mut b = Bench::launch(folder).unwrap();
    assert_eq!(b.app.scene_offers.len(), 1, "offered at the next start");
    b.frame(false);
    b.app.recover_scene();
    assert!(b.app.main.is_some() && b.app.project.modified());
    assert_eq!(b.app.project.history.graph().nodes().count(), 2);
    assert_eq!(nodes(&b.file("intro.projekt")), 1, "the scene file is untouched");
    assert_eq!((b.app.remote.scene, b.app.remote.scene_name.as_str()), (Some(1), "intro"));
    b.app.save_open_documents().unwrap();
    b.frame(false);
    assert_eq!(b.drafts(), 0);
    b.end();
}

#[test]
fn a_session_copy_is_recovered_only_over_a_saved_document() {
    let Some(b) = Bench::new("session-copy") else { return };
    // A second instance on the same configuration crashes with unsaved work.
    let mut second = Configuration::at(b.file("config"));
    assert!(second.claim_session().is_some());
    let mut work = Project::open(&b.file("other.projekt")).unwrap();
    add_color(&mut work);
    work.write_autosave(&second).unwrap();
    let copy = second.autosave();
    drop(second);
    let folder = b.folder.clone();
    drop(b);

    let mut b = Bench::launch(folder).unwrap();
    assert_eq!(b.app.session_offers.len(), 1, "offered at the next start");
    b.frame(false);
    add_color(&mut b.app.project);
    b.app.recover_session();
    assert_eq!(b.app.project.path.as_deref(), Some(b.file("main.projekt").as_path()), "refused");
    assert!(copy.exists() && b.app.session_offers.len() == 1);
    b.app.save_open_documents().unwrap();
    b.app.recover_session();
    assert_eq!(b.app.project.path.as_deref(), Some(b.file("other.projekt").as_path()));
    assert!(b.app.project.modified());
    assert_eq!(b.app.project.history.graph(), work.history.graph());
    assert_eq!(nodes(&b.file("other.projekt")), 0, "the file is untouched");
    assert_eq!(nodes(&b.file("config/autosave.projekt")), 1, "the work is in the automatic copy");
    assert!(!copy.exists());
    b.end();
}

#[test]
fn a_scene_asked_by_a_project_never_enters_the_next_one() {
    let Some(mut b) = Bench::new("late-scene") else { return };
    b.load_scene(1);
    let (tx, rx) = mpsc::channel();
    b.app.loading_scene = Some(SceneRequest::new(2, b.file("finale.projekt"), b.app.session, rx));
    b.app.ableton_edit = Some(b.app.main().history.graph().ableton().clone());
    b.app.receive_scene();
    assert!(b.app.loading_scene.is_some(), "still being read");
    let other = b.file("other.projekt");
    b.app.replace(Replacement::Open(other.clone()));
    let mut late = Project::empty();
    add_color(&mut late);
    tx.send(Ok(late.history.graph().clone())).unwrap();
    b.app.receive_scene();
    assert!(b.app.loading_scene.is_none() && b.app.main.is_none());
    assert_eq!(b.app.project.path.as_deref(), Some(other.as_path()));
    assert_eq!(b.app.project.history.graph().nodes().count(), 0);
    // Neither the state sent to the Master nor the scene table window speak of the old project.
    assert_eq!((b.app.remote.scene, b.app.remote.status().scene.as_str()), (None, ""));
    assert!(b.app.ableton_edit.is_none());
    b.end();
}

#[test]
fn a_late_scene_does_not_replace_code_being_typed() {
    let Some(mut b) = Bench::new("scene-typing") else { return };
    b.load_scene(1);
    let (tx, rx) = mpsc::channel();
    b.app.loading_scene = Some(SceneRequest::new(2, b.file("finale.projekt"), b.app.session, rx));
    let n = b.type_code("// being typed");
    tx.send(Ok(Graph::new())).unwrap();
    b.app.receive_scene();
    assert_eq!(code_of(&b.app.project, n), Some(ParamValue::Text("// being typed".into())));
    assert_eq!(b.app.remote.scene, Some(1), "the scene on screen stays");
    b.end();
}

#[test]
fn saving_writes_the_note_being_typed_and_keeps_its_window() {
    let Some(mut b) = Bench::new("save-note") else { return };
    b.type_note("last words");
    let file = b.file("main.projekt");
    b.app.save(&file).unwrap();
    assert_eq!(note_of(&Project::open(&file).unwrap()), "last words");
    assert!(!b.app.modified_open(), "nothing is left to save");
    assert_eq!(b.app.comments.edit.as_ref().map(|e| e.text.as_str()), Some("last words"));
    let revision = b.app.project.history.graph().revision();
    b.app.save(&file).unwrap();
    assert_eq!(b.app.project.history.graph().revision(), revision, "no undo step without a change");
    b.end();
}

#[test]
fn a_late_scene_does_not_replace_a_note_being_typed() {
    let Some(mut b) = Bench::new("scene-note") else { return };
    b.load_scene(1);
    let (tx, rx) = mpsc::channel();
    b.app.loading_scene = Some(SceneRequest::new(2, b.file("finale.projekt"), b.app.session, rx));
    b.type_note("being typed");
    tx.send(Ok(Graph::new())).unwrap();
    b.app.receive_scene();
    assert_eq!(note_of(&b.app.project), "being typed");
    assert_eq!(b.app.remote.scene, Some(1), "the scene on screen stays");
    b.end();
}

#[test]
fn closing_without_saving_leaves_no_refused_change_in_the_session() {
    let Some(mut b) = Bench::new("discard-session") else { return };
    b.load_scene(1);
    add_color(b.app.main_mut());
    add_color(&mut b.app.project);
    assert!(!b.close());
    b.app.answer_confirmation(Answer::Discard);
    assert!(b.close());
    eframe::App::on_exit(&mut b.app);
    // The session copy holds what the main project's file holds: the refused changes are gone.
    let saved = std::fs::read_to_string(b.file("main.projekt")).unwrap();
    assert_eq!(std::fs::read_to_string(b.file("config/autosave.projekt")).unwrap(), saved);
    b.end();
}

#[test]
fn a_file_chosen_for_a_replaced_document_is_dropped() {
    let Some(mut b) = Bench::new("late-file") else { return };
    add_color(&mut b.app.project);
    let target = b.file("late.projekt");
    let pending = Pending::answered(Outcome::Chosen(target.clone()));
    b.app.file_choice = Some((FileChoice::SaveProject { then: Some(Replacement::Close) }, b.app.session, pending));
    b.app.ableton_browse = Some((0, b.app.session, Pending::answered(Outcome::Chosen(b.file("finale.projekt")))));
    b.app.replace(Replacement::New);
    b.app.receive_file_choice();
    let told = projekt_i18n::t!("toast.file_dialog.stale_close");
    assert!(b.app.toasts.list().iter().any(|t| t.text == told), "the closing given up is told");
    b.app.receive_scene_chosen();
    assert!(!target.exists(), "the new project is not written in the file of the old one");
    assert!(!b.app.quitting && b.app.ableton_edit.is_none());
    b.end();
}

#[test]
fn closing_or_opening_tells_about_an_unsaved_calibration_measurement() {
    let Some(mut b) = Bench::new("measurement") else { return };
    b.app.calibration.measured_for_test();
    assert!(!b.close(), "the window stays open");
    assert!(b.app.unsaved_documents().is_empty() && matches!(b.app.confirmation, Some(Replacement::Close)));
    b.app.answer_confirmation(Answer::Cancel);
    // Another project: asked too, and the measurement is still there afterwards.
    let other = b.file("other.projekt");
    b.app.request_replacement(Replacement::Open(other.clone()));
    assert!(b.app.confirmation.is_some());
    b.app.answer_confirmation(Answer::Discard);
    assert_eq!(b.app.project.path.as_deref(), Some(other.as_path()));
    assert!(b.app.calibration.unsaved() && !b.close());
    b.app.answer_confirmation(Answer::Discard);
    assert!(b.close(), "given up by choice");
    b.end();
}
