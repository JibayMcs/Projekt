//! Open project: graph history, *.projekt file, autosave.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use projekt_graph::{Graph, History};
use projekt_i18n::t;

use crate::instance_lock::{self, Lock};

/// Example project, loaded on first launch.
pub const DEMO: &str = include_str!("../../../examples/v3/demo.projekt");

pub struct Project {
    pub history: History,
    pub path: Option<PathBuf>,
    /// Graph as held by the user's file: reference for [`Project::modified`]. `None` when a
    /// recovered session has no readable file: modified until saved.
    saved: Option<Graph>,
    revision_saved: u64,
    revision_auto: u64,
    /// Last answer of [`Project::modified`] and the revision it is about: asked on every frame, it
    /// compares the graphs once per revision. Forgotten when `saved` changes.
    modified_memo: Cell<Option<(u64, bool)>>,
}

impl Project {
    pub fn from_graph(graph: Graph, path: Option<PathBuf>) -> Self {
        let r = graph.revision();
        Self {
            saved: Some(graph.clone()),
            history: History::new(graph),
            path,
            revision_saved: r,
            revision_auto: r,
            modified_memo: Cell::new(None),
        }
    }

    pub fn empty() -> Self {
        Self::from_graph(Graph::new(), None)
    }

    pub fn demo() -> Self {
        Self::from_graph(Graph::from_json(DEMO).expect("the example project is valid"), None)
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| t!("io.read", path = path.display(), error = e))?;
        let g = Graph::from_json(&text).map_err(|e| format!("{} : {e}", path.display()))?;
        Ok(Self::from_graph(g, Some(path.to_path_buf())))
    }

    /// Opens `path`. If it does not exist yet, creates the empty project at that path and writes
    /// it right away: the file opened as an argument exists from launch, and autosave
    /// maintains it afterwards.
    pub fn open_or_create(path: &Path) -> Result<Self, String> {
        if path.exists() {
            return Self::open(path);
        }
        let mut p = Self::empty();
        p.save_under(path)?;
        Ok(p)
    }

    /// Project reloaded from the session copy: compared with what its file holds, not with
    /// itself. Without a file, only real work (neither empty nor the example) is unsaved.
    fn recovered(draft: Graph, path: Option<PathBuf>) -> Self {
        let on_disk = match &path {
            Some(file) => std::fs::read_to_string(file).ok().and_then(|t| Graph::from_json(&t).ok()),
            None if same_content(&draft, Self::demo().history.graph()) => Some(draft.clone()),
            None => Some(Graph::new()),
        };
        let unchanged = on_disk.as_ref().is_some_and(|g| same_content(&draft, g));
        let mut project = Self::from_graph(draft, path);
        if !unchanged {
            project.saved = on_disk;
            // No revision of the history stands for the file's content.
            project.revision_saved = u64::MAX;
            project.modified_memo.set(None);
        }
        project
    }

    pub fn save_under(&mut self, path: &Path) -> Result<(), String> {
        write(path, &self.history.graph().to_json())?;
        self.path = Some(path.to_path_buf());
        self.saved = Some(self.history.graph().clone());
        self.revision_saved = self.history.graph().revision();
        self.modified_memo.set(None);
        Ok(())
    }

    /// Modified since the last save? Compared on content (nodes, links, notes and frames,
    /// control panels, presets and cues): undoing back to the saved state makes a project
    /// unmodified. The revision is only a shortcut (same revision, same content).
    pub fn modified(&self) -> bool {
        let g = self.history.graph();
        let Some(saved) = &self.saved else { return true };
        let revision = g.revision();
        if revision == self.revision_saved {
            return false;
        }
        if let Some((known, answer)) = self.modified_memo.get()
            && known == revision
        {
            return answer;
        }
        let answer = !same_content(g, saved);
        self.modified_memo.set(Some((revision, answer)));
        answer
    }

    pub fn needs_autosave(&self) -> bool {
        self.history.graph().revision() != self.revision_auto
    }

    /// Autosave: only writes the session copy (never the user's file, which is only written by
    /// Ctrl+S, `save_project` or the initial creation), then remembers the path for the next
    /// launch.
    pub fn write_autosave(&mut self, config: &Configuration) -> Result<(), String> {
        config.write_session(&self.history.graph().to_json(), self.path.as_deref())?;
        self.revision_auto = self.history.graph().revision();
        Ok(())
    }

    /// Session copy after "Do not save": the refused changes must not come back at the next launch.
    /// It holds what the file holds, or an empty session when the document was never saved.
    pub fn write_discarded_autosave(&self, config: &Configuration) -> Result<(), String> {
        let saved = self
            .path
            .as_deref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .filter(|text| Graph::from_json(text).is_ok())
            .unwrap_or_else(|| Graph::new().to_json());
        config.write_session(&saved, self.path.as_deref())
    }
}

/// Do both graphs hold the same work? Revision and id counters are ignored.
fn same_content(a: &Graph, b: &Graph) -> bool {
    a.nodes().eq(b.nodes())
        && a.links().eq(b.links())
        && a.comments().eq(b.comments())
        && a.panels() == b.panels()
        && a.show() == b.show()
        && a.resolution() == b.resolution()
        && a.ableton() == b.ableton()
}

/// Do both paths designate the same file, whether it exists yet or not? Relative paths and
/// symbolic links are resolved; case is ignored where the file system ignores it.
pub fn same_target(a: &Path, b: &Path) -> bool {
    fn resolve(path: &Path) -> PathBuf {
        let resolved = path.canonicalize().unwrap_or_else(|_| {
            let folder = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
            match (folder.canonicalize(), path.file_name()) {
                (Ok(folder), Some(name)) => folder.join(name),
                _ => std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()),
            }
        });
        if cfg!(any(windows, target_os = "macos")) {
            PathBuf::from(resolved.to_string_lossy().to_lowercase())
        } else {
            resolved
        }
    }
    resolve(a) == resolve(b)
}

/// Saves the current document, to `path` if given, otherwise to its own file, and the main
/// project if it was modified while a scene is loaded. Returns the file written. A target
/// that is the main project's file is refused before anything is written: the scene would
/// replace it.
pub fn save_document(current: &mut Project, main: &mut Option<Project>, path: Option<&Path>) -> Result<PathBuf, String> {
    let target = path
        .map(Path::to_path_buf)
        .or_else(|| current.path.clone())
        .ok_or_else(|| t!("project.error.no_file"))?;
    if let Some(other) = main.as_ref().and_then(|p| p.path.as_deref())
        && same_target(&target, other)
    {
        return Err(t!("project.error.other_document", path = target.display()));
    }
    if let Some(p) = main.as_mut().filter(|p| p.modified())
        && let Some(c) = p.path.clone()
    {
        p.save_under(&c)?;
    }
    current.save_under(&target)?;
    Ok(target)
}

/// Puts a scene in place of the current document. The main project (path, scene table, slot
/// names, autosave) is set aside in `principal` on the first load and stays there on later
/// ones: the scene does not replace it. The current document becomes the scene's file, and its
/// edits are saved to that file.
pub fn put_scene(current: &mut Project, main: &mut Option<Project>, scene: Project) {
    let previous = std::mem::replace(current, scene);
    main.get_or_insert(previous);
}

/// Saves the open documents that hold unsaved changes, each into its own file, and returns the
/// files written. Stops at the first failure: what is not written stays modified.
pub fn save_modified(current: &mut Project, main: &mut Option<Project>) -> Result<Vec<PathBuf>, String> {
    let mut written = vec![];
    if let Some(p) = main.as_mut().filter(|p| p.modified()) {
        let path = p.path.clone().ok_or_else(|| t!("project.error.no_file"))?;
        p.save_under(&path)?;
        written.push(path);
    }
    if current.modified() {
        written.push(save_document(current, main, None)?);
    }
    Ok(written)
}

/// Which documents are open. A request answered later (scene being read, file explorer) keeps the
/// session it was made in: its answer is dropped if the document it was meant for is gone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DocumentSession {
    project: u64,
    document: u64,
}

impl DocumentSession {
    /// The main project was replaced, hence the displayed document too.
    pub fn replace_project(&mut self) {
        self.project += 1;
        self.document += 1;
    }

    /// A scene replaced the displayed document; the main project is still the same.
    pub fn replace_document(&mut self) {
        self.document += 1;
    }

    /// Is the main project still the one of `other`?
    pub fn same_project(self, other: Self) -> bool {
        self.project == other.project
    }
}

/// Most drafts kept on disk (one per scene a Master can load): beyond, the oldest ones go.
const MAX_SCENE_DRAFTS: usize = projekt_graph::Ableton::SCENES_MAX;

/// Content of a draft file.
#[derive(serde::Serialize, serde::Deserialize)]
struct DraftFile {
    scene: PathBuf,
    main: Option<PathBuf>,
    graph: String,
}

/// Unsaved changes of a scene, left by a session that ended before saving them.
pub struct SceneDraft {
    file: PathBuf,
    /// File of the scene: never written by the draft.
    pub scene: PathBuf,
    graph: Graph,
    /// Hash of the graph as written, see [`SceneDrafts::discard`].
    content: String,
}

impl SceneDraft {
    /// The scene with its unsaved changes, compared with what its file holds.
    pub fn project(&self) -> Project {
        Project::recovered(self.graph.clone(), Some(self.scene.clone()))
    }
}

/// Draft written for the scene being edited.
struct OwnDraft {
    file: PathBuf,
    scene: PathBuf,
    revision: u64,
}

/// Suffix of a run which could not take its lock: its drafts are never deleted by another run.
const UNLOCKED: &str = "-unlocked";

/// Run that wrote a draft, as seen by another one.
enum Owner {
    /// Still running: its draft is none of our business.
    Alive,
    /// Ended. Its lock is held while its draft is handled.
    Dead(Option<instance_lock::Held>),
    /// Cannot tell: the draft is offered but never deleted.
    Unknown,
}

impl Owner {
    /// Owner of what the lock file `lock` protects.
    fn of(lock: &Path) -> Self {
        match instance_lock::acquire(lock, false) {
            Lock::Acquired(file) => Self::Dead(Some(file)),
            Lock::Missing => Self::Dead(None),
            Lock::Busy => Self::Alive,
            Lock::Unknown(e) => {
                log::warn!("lock {}: owner unknown: {e}", lock.display());
                Self::Unknown
            }
        }
    }
}

/// Automatic copies of the scenes, next to the autosave of the main project but apart from it. A
/// draft exists only while its scene has unsaved changes. Each run writes its own files, so a
/// draft not answered yet is never overwritten, and holds a lock which tells the other running
/// instances to leave them alone.
pub struct SceneDrafts {
    folder: PathBuf,
    /// Distinguishes the files of this run.
    run: String,
    /// Lock of this run, taken before its first draft.
    lock: Option<instance_lock::Held>,
    own: Option<OwnDraft>,
    /// The notice about the drafts kept beyond the limit was given (once per run).
    kept_notice: bool,
}

impl SceneDrafts {
    pub fn new(config: &Configuration) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let run = format!("{now}-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed));
        Self { folder: config.folder().join("scene-drafts"), run, lock: None, own: None, kept_notice: false }
    }

    /// Keeps the draft in step with the open documents: removed as soon as `scene` (`None`
    /// without a loaded scene) has nothing left to save or is another one, written if `write` and
    /// if it changed. Returns the notice to show once, if drafts had to be kept beyond the limit.
    pub fn follow(&mut self, scene: Option<&Project>, main: Option<&Path>, write: bool) -> Result<Option<String>, String> {
        let scene = scene.filter(|p| p.modified()).and_then(|p| Some((absolute(p.path.as_deref()?), p.history.graph())));
        let Some((path, graph)) = scene else {
            self.abandon();
            return Ok(None);
        };
        if self.own.as_ref().is_some_and(|o| o.scene != path) {
            self.abandon();
        }
        if !write || self.own.as_ref().is_some_and(|o| o.revision == graph.revision()) {
            return Ok(None);
        }
        let file = match &self.own {
            Some(o) => o.file.clone(),
            None => self.new_file(&path),
        };
        let content = DraftFile { scene: path.clone(), main: main.map(absolute), graph: graph.to_json() };
        let created = !file.exists();
        write_draft(&file, &content)?;
        self.own = Some(OwnDraft { file, scene: path, revision: graph.revision() });
        // The number of drafts only grows with a new file: the others are not read again before.
        Ok(if created { self.prune() } else { None })
    }

    /// File of this run for the draft of the scene `path`, the lock of the run being taken first.
    fn new_file(&mut self, path: &Path) -> PathBuf {
        if self.lock.is_none() && !self.run.ends_with(UNLOCKED) {
            let lock = self.lock_file(&self.run);
            let taken = std::fs::create_dir_all(&self.folder).map(|()| instance_lock::acquire(&lock, true));
            match taken {
                Ok(Lock::Acquired(file)) => self.lock = Some(file),
                _ => {
                    log::warn!("scene drafts lock {} not taken", lock.display());
                    self.run.push_str(UNLOCKED);
                }
            }
        }
        self.folder.join(format!("{:016x}-{}.json", path_hash(path), self.run))
    }

    fn lock_file(&self, run: &str) -> PathBuf {
        self.folder.join(format!("{run}.lock"))
    }

    /// Who wrote the draft `file`, and are they still running?
    fn owner(&self, file: &Path) -> Owner {
        let Some(run) = run_of(file) else { return Owner::Unknown };
        if run == self.run {
            return Owner::Dead(None);
        }
        if run.ends_with(UNLOCKED) {
            return Owner::Unknown;
        }
        Owner::of(&self.lock_file(run))
    }

    /// The draft `file` of the ended run `owner` was removed or adopted: the lock file of that run
    /// goes with its last draft. No run takes the lock of another one's name: nobody can hold it.
    fn release(&self, file: &Path, owner: Owner) {
        let (Owner::Dead(Some(lock)), Some(run)) = (owner, run_of(file)) else { return };
        // Closed first: Windows does not remove an open file.
        drop(lock);
        if !self.has_drafts(run) {
            let _ = std::fs::remove_file(self.lock_file(run));
        }
    }

    /// Does the run `run` still have a draft on disk?
    fn has_drafts(&self, run: &str) -> bool {
        self.files().iter().any(|f| run_of(f) == Some(run))
    }

    /// Removes the draft of the scene being edited (saved, or given up by the user).
    pub fn abandon(&mut self) {
        if let Some(own) = self.own.take() {
            remove_draft(&own.file);
        }
    }

    /// Drafts of the scenes of the project `main`, or of the scene file `scene`, newest first.
    /// Those that hold nothing more than their scene file are removed. The drafts of another
    /// running instance are ignored.
    pub fn find(&self, main: Option<&Path>, scene: Option<&Path>) -> Vec<SceneDraft> {
        let same = |a: Option<&Path>, b: Option<&Path>| a.zip(b).is_some_and(|(a, b)| same_target(a, b));
        let mut found = vec![];
        for file in self.files().into_iter().filter(|f| self.own.as_ref().is_none_or(|o| o.file != *f)) {
            let owner = self.owner(&file);
            if matches!(owner, Owner::Alive) {
                continue;
            }
            let Some((draft_main, draft)) = read_draft(&file) else { continue };
            if std::fs::read_to_string(declined_mark(&file)).is_ok_and(|m| m == draft.content) {
                continue;
            }
            if !same(draft_main.as_deref(), main) && !same(Some(&draft.scene), scene) {
                continue;
            }
            if draft.project().modified() {
                found.push(draft);
            } else if matches!(owner, Owner::Dead(_)) {
                remove_draft(&draft.file);
                self.release(&draft.file, owner);
            }
        }
        found
    }

    /// The draft was put back in the editor: it is now the one of the scene being edited.
    /// Its file takes the name of this run, so that the other instances leave it alone. A draft
    /// which may belong to a running instance stays where it is, and is copied.
    pub fn adopt(&mut self, draft: &SceneDraft) {
        let scene = absolute(&draft.scene);
        let file = self.new_file(&scene);
        let owner = self.owner(&draft.file);
        let moved = matches!(owner, Owner::Dead(_)) && std::fs::rename(&draft.file, &file).is_ok();
        if moved {
            self.release(&draft.file, owner);
        }
        // Not moved: written again at the next backup.
        let revision = if moved { draft.graph.revision() } else { u64::MAX };
        self.own = Some(OwnDraft { file, scene, revision });
    }

    /// The user gave up the changes of `draft`. If its owner may still be running, the file stays
    /// and a mark next to it keeps this content from being offered again; changes written later by
    /// that owner are another content, offered in turn.
    pub fn discard(&self, draft: &SceneDraft) {
        match self.owner(&draft.file) {
            owner @ Owner::Dead(_) => {
                remove_draft(&draft.file);
                self.release(&draft.file, owner);
            }
            Owner::Alive | Owner::Unknown => {
                if let Err(e) = write(&declined_mark(&draft.file), &draft.content) {
                    log::warn!("scene draft {} not marked as declined: {e}", draft.file.display());
                }
            }
        }
    }

    /// Draft files, newest first.
    fn files(&self) -> Vec<PathBuf> {
        let mut files: Vec<_> = std::fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).ok(), p))
            .collect();
        files.sort();
        files.into_iter().rev().map(|(_, p)| p).collect()
    }

    /// Beyond [`MAX_SCENE_DRAFTS`], the oldest drafts are removed only when they hold nothing
    /// unsaved: a draft whose work was never offered to the user is kept, and the first time the
    /// notice names the folder that holds them.
    fn prune(&mut self) -> Option<String> {
        let own = self.own.as_ref().map(|o| o.file.clone());
        let mut kept = 0;
        for file in self.files().into_iter().filter(|f| Some(f) != own.as_ref()).skip(MAX_SCENE_DRAFTS - 1) {
            let owner = self.owner(&file);
            match read_draft(&file) {
                _ if matches!(owner, Owner::Alive) => {}
                Some((_, draft)) if matches!(owner, Owner::Dead(_)) && !draft.project().modified() => {
                    remove_draft(&file);
                    self.release(&file, owner);
                }
                _ => kept += 1,
            }
        }
        if kept == 0 || std::mem::replace(&mut self.kept_notice, true) {
            return None;
        }
        Some(projekt_i18n::t!("project.scene_drafts.kept", limit = MAX_SCENE_DRAFTS, folder = self.folder.display()))
    }
}

impl Drop for SceneDrafts {
    /// The lock file goes with the run if it left no draft.
    fn drop(&mut self) {
        if self.lock.take().is_none() {
            return;
        }
        if !self.has_drafts(&self.run) {
            let _ = std::fs::remove_file(self.lock_file(&self.run));
        }
    }
}

/// Run that wrote the draft `file`, according to its name.
fn run_of(file: &Path) -> Option<&str> {
    file.file_stem()?.to_str()?.split_once('-').map(|(_, run)| run)
}

/// Reads a draft file: the main project it was made for, and the draft. `None` if unreadable.
fn read_draft(file: &Path) -> Option<(Option<PathBuf>, SceneDraft)> {
    let content = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str::<DraftFile>(&t).ok())?;
    let graph = Graph::from_json(&content.graph).ok()?;
    let hash = format!("{:016x}", fnv1a(&content.graph));
    Some((content.main, SceneDraft { file: file.to_path_buf(), scene: content.scene, graph, content: hash }))
}

/// Mark of a draft that the user declined but that could not be removed.
fn declined_mark(draft: &Path) -> PathBuf {
    draft.with_extension("declined")
}

fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

fn path_hash(path: &Path) -> u64 {
    fnv1a(&path.to_string_lossy())
}

/// FNV-1a: the same from one version to the next, unlike the hasher of the standard library.
fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

fn write_draft(file: &Path, content: &DraftFile) -> Result<(), String> {
    let text = serde_json::to_string(content).map_err(|e| t!("io.write", path = file.display(), error = e))?;
    write(file, &text)
}

fn remove_draft(file: &Path) {
    if let Err(e) = std::fs::remove_file(file)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("scene draft {} not removed: {e}", file.display());
    }
    let _ = std::fs::remove_file(declined_mark(file));
}

/// File that a write to `path` must replace: the end of the chain of symbolic links, which may
/// not exist yet. Renaming over `path` itself would replace the link by a regular file.
fn link_target(path: &Path) -> Result<PathBuf, String> {
    let mut target = path.to_path_buf();
    // Same limit as Linux.
    for _ in 0..40 {
        let Ok(next) = std::fs::read_link(&target) else { return Ok(target) };
        target = match target.parent() {
            Some(folder) => folder.join(next),
            None => next,
        };
    }
    Err(t!("io.write", path = path.display(), error = "symbolic link loop"))
}

fn write(path: &Path, content: &str) -> Result<(), String> {
    let path = &link_target(path)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| t!("io.create", path = parent.display(), error = e))?;
    }
    // Atomic write: a crash never leaves a truncated file. The temporary file is this write's
    // own (full target name, process, counter): two neighboring writes never mix.
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}-{}.tmp", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    let tmp = path.with_file_name(name);
    let written = std::fs::write(&tmp, content)
        .map_err(|e| t!("io.write", path = tmp.display(), error = e))
        .and_then(|()| std::fs::rename(&tmp, path).map_err(|e| t!("io.write", path = path.display(), error = e)));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// Unsaved work of an ended run, kept in a `session-*.projekt` file of the configuration folder.
pub struct SessionCopy {
    file: PathBuf,
    /// File of the project, if it had one: never written by the copy.
    pub path: Option<PathBuf>,
    graph: Graph,
    /// Hash of the graph as written, see [`Configuration::settle_session_copy`].
    content: String,
}

impl SessionCopy {
    /// The project with its unsaved changes, compared with what its file holds.
    pub fn project(&self) -> Project {
        Project::recovered(self.graph.clone(), self.path.clone())
    }

    fn read(file: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(file).ok()?;
        let graph = Graph::from_json(&text).ok()?;
        let path = std::fs::read_to_string(origin_file(file)).ok().map(PathBuf::from);
        Some(Self { file: file.to_path_buf(), path, graph, content: format!("{:016x}", fnv1a(&text)) })
    }

    /// Who wrote the copy `file`? A copy set aside by [`Configuration::session_before`] has no lock:
    /// its run had already ended.
    fn owner(file: &Path) -> Owner {
        if file.file_stem().and_then(|s| s.to_str()).is_none_or(|s| s.ends_with(UNLOCKED)) {
            return Owner::Unknown;
        }
        Owner::of(&copy_lock(file))
    }
}

/// File next to a session copy which holds the path of its project.
fn origin_file(copy: &Path) -> PathBuf {
    copy.with_extension("path")
}

/// Lock of the instance which writes a session copy.
fn copy_lock(copy: &Path) -> PathBuf {
    copy.with_extension("lock")
}

/// Writes a session copy and, next to it, the path of its project. While the path changes the copy
/// has none: a crash at that moment never ties it to the file of another project.
fn write_session_copy(copy: &Path, content: &str, path: Option<&Path>) -> Result<(), String> {
    let origin = origin_file(copy);
    let wanted = path.map(|p| absolute(p).to_string_lossy().into_owned());
    let known = std::fs::read_to_string(&origin).ok();
    if known == wanted {
        return write(copy, content);
    }
    if known.is_some() {
        std::fs::remove_file(&origin).map_err(|e| t!("io.write", path = origin.display(), error = e))?;
    }
    write(copy, content)?;
    wanted.map_or(Ok(()), |path| write(&origin, &path))
}

/// Removes a session copy and the files next to it, then its lock, held by `lock`. Nothing else
/// goes if the copy itself cannot be removed.
fn remove_session_copy(copy: &Path, lock: Option<instance_lock::Held>) {
    if let Err(e) = std::fs::remove_file(copy)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("session copy {} not removed: {e}", copy.display());
        return;
    }
    let _ = std::fs::remove_file(origin_file(copy));
    let _ = std::fs::remove_file(declined_mark(copy));
    // Closed first: Windows does not remove an open file.
    drop(lock);
    let _ = std::fs::remove_file(copy_lock(copy));
}

/// Who the session files of the configuration folder (`autosave.projekt`, `path.txt`) belong to.
enum Session {
    /// This instance; the lock is held once claimed (see [`Configuration::claim_session`]).
    Owned(#[expect(dead_code, reason = "held, never read")] Option<instance_lock::Held>),
    /// Another running instance, maybe: they are never written, and this instance keeps its
    /// automatic copy in a file of its own, with a lock which tells the others that it runs.
    Elsewhere { copy: PathBuf, lock: Option<instance_lock::Held> },
}

/// Projekt configuration folder.
pub struct Configuration {
    folder: PathBuf,
    session: Session,
}

impl Configuration {
    pub fn standard() -> Self {
        Self::at(dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("projekt"))
    }

    pub fn at(folder: PathBuf) -> Self {
        Self { folder, session: Session::Owned(None) }
    }

    /// Takes the session files for this instance, as long as it lives. If another one holds them,
    /// or if that cannot be told, they are left alone and the returned message, to be shown, says
    /// where the automatic copy of this instance goes.
    pub fn claim_session(&mut self) -> Option<String> {
        let lock = self.folder.join("session.lock");
        let taken = std::fs::create_dir_all(&self.folder).map(|()| instance_lock::acquire(&lock, true));
        if let Ok(Lock::Acquired(file)) = taken {
            self.session = Session::Owned(Some(file));
            return None;
        }
        let mut copy = self.new_session_copy("");
        let lock = match instance_lock::acquire(&copy_lock(&copy), true) {
            Lock::Acquired(file) => Some(file),
            _ => {
                log::warn!("session copy lock {} not taken", copy_lock(&copy).display());
                copy = self.new_session_copy(UNLOCKED);
                None
            }
        };
        let message = t!("project.session.other_instance", path = copy.display());
        self.session = Session::Elsewhere { copy, lock };
        Some(message)
    }

    /// Name for a new session copy, never used before.
    fn new_session_copy(&self, suffix: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let count = COUNTER.fetch_add(1, Ordering::Relaxed);
        self.folder.join(format!("session-{}-{}-{count}{suffix}.projekt", unix_timestamp(), std::process::id()))
    }

    /// Session copies of ended runs that hold unsaved work, newest first. Those that hold nothing
    /// more than their file are removed, those of a running instance are ignored, and an unreadable
    /// one is left alone.
    pub fn session_copies(&self) -> Vec<SessionCopy> {
        let mut files: Vec<_> = std::fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with("session-") && n.ends_with(".projekt")))
            .map(|e| (e.metadata().and_then(|m| m.modified()).ok(), e.path()))
            .filter(|(_, file)| *file != self.autosave())
            .collect();
        files.sort();
        let mut found = vec![];
        for (_, file) in files.into_iter().rev() {
            let owner = SessionCopy::owner(&file);
            if matches!(owner, Owner::Alive) {
                continue;
            }
            let Some(copy) = SessionCopy::read(&file) else {
                log::warn!("session copy {} unreadable, left in place", file.display());
                continue;
            };
            if std::fs::read_to_string(declined_mark(&file)).is_ok_and(|m| m == copy.content) {
                continue;
            }
            if copy.project().modified() {
                found.push(copy);
            } else if let Owner::Dead(lock) = owner {
                remove_session_copy(&file, lock);
            }
        }
        found
    }

    /// The work of `copy` was given up by the user, or is now in the automatic copy of this
    /// instance: it is not offered again. If its owner may still be running, the file stays with a
    /// mark about this content.
    pub fn settle_session_copy(&self, copy: &SessionCopy) {
        match SessionCopy::owner(&copy.file) {
            Owner::Dead(lock) => remove_session_copy(&copy.file, lock),
            Owner::Alive | Owner::Unknown => {
                if let Err(e) = write(&declined_mark(&copy.file), &copy.content) {
                    log::warn!("session copy {} not marked as settled: {e}", copy.file.display());
                }
            }
        }
    }

    /// End of a run with nothing left to recover: its own copy goes. The shared one stays.
    pub fn remove_own_session_copy(&mut self) {
        if let Session::Elsewhere { copy, lock } = &mut self.session {
            remove_session_copy(copy, lock.take());
        }
    }

    /// Configuration folder (update preferences, session, library...).
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Local component library (`*.projekt-comp` files).
    pub fn components(&self) -> PathBuf {
        self.folder.join("components")
    }

    /// Automatic copy written by this instance.
    pub fn autosave(&self) -> PathBuf {
        match &self.session {
            Session::Owned(_) => self.folder.join("autosave.projekt"),
            Session::Elsewhere { copy, .. } => copy.clone(),
        }
    }

    /// Writes the automatic copy of this instance and the path of its project.
    fn write_session(&self, content: &str, path: Option<&Path>) -> Result<(), String> {
        match &self.session {
            Session::Owned(_) => {
                write(&self.autosave(), content)?;
                self.remember_path(path);
                Ok(())
            }
            Session::Elsewhere { copy, .. } => write_session_copy(copy, content, path),
        }
    }

    fn file_path(&self) -> PathBuf {
        self.folder.join("path.txt")
    }

    /// Remembered preview mode (raw file content, to be validated by the caller).
    pub fn mode_preview(&self) -> Option<String> {
        std::fs::read_to_string(self.folder.join("preview.txt")).ok()
    }

    /// Remembered interface layout (panel widths...), default on first launch.
    pub fn layout(&self) -> crate::layout::Layout {
        std::fs::read_to_string(self.folder.join("layout.txt"))
            .map(|t| crate::layout::Layout::from_text(&t))
            .unwrap_or_default()
    }

    pub fn remember_layout(
        &self,
        m: &crate::layout::Layout,
    ) -> Result<(), String> {
        write(&self.folder.join("layout.txt"), &m.to_text())
    }

    pub fn remember_mode_preview(&self, name: &str) -> Result<(), String> {
        write(&self.folder.join("preview.txt"), name)
    }

    /// Remembered frame rate limit; the default on first launch or if the value is unknown.
    pub fn limit_frame_rate(&self) -> crate::frame_rate::FrameLimit {
        std::fs::read_to_string(self.folder.join("frame_rate.txt"))
            .ok()
            .and_then(|t| crate::frame_rate::FrameLimit::from_key(&t))
            .unwrap_or_default()
    }

    pub fn remember_limit_frame_rate(&self, limit: crate::frame_rate::FrameLimit) -> Result<(), String> {
        write(&self.folder.join("frame_rate.txt"), limit.key())
    }

    /// State of the performance view (preferences, see `crate::performance_view::store`).
    pub fn performance_view(&self) -> crate::performance_view::store::Stored {
        std::fs::read_to_string(self.folder.join("performance_view.txt")).map(|t| crate::performance_view::store::Stored::from_text(&t)).unwrap_or_default()
    }

    pub fn remember_performance_view(&self, state: &crate::performance_view::store::Stored) -> Result<(), String> {
        write(&self.folder.join("performance_view.txt"), &state.to_text())
    }

    /// Recent projects, most recent first (empty on first launch).
    pub fn recent(&self) -> crate::recent::Recent {
        std::fs::read_to_string(self.folder.join("recent.txt")).map(|t| crate::recent::Recent::from_text(&t)).unwrap_or_default()
    }

    pub fn remember_recent(&self, recent: &crate::recent::Recent) -> Result<(), String> {
        write(&self.folder.join("recent.txt"), &recent.to_text())
    }

    fn unfinished_recordings(&self) -> PathBuf {
        self.folder.join("unfinished_recordings.txt")
    }

    /// Live recordings cut by the closing of the application: written to the journal, and kept
    /// for the next launch, since no window is left to tell it.
    pub fn remember_unfinished_recordings(&self, recordings: &[PathBuf]) {
        use std::io::Write;
        if recordings.is_empty() {
            return;
        }
        let lines: String = recordings.iter().map(|p| format!("{}\n", absolute(p).display())).collect();
        for path in lines.lines() {
            log::error!("live recording not finished when closing, the file may be incomplete: {path}");
        }
        // Appended: another instance may have left its own.
        let file = self.unfinished_recordings();
        let written = std::fs::create_dir_all(&self.folder)
            .and_then(|()| std::fs::OpenOptions::new().create(true).append(true).open(&file))
            .and_then(|mut f| f.write_all(lines.as_bytes()));
        if let Err(e) = written {
            log::error!("{} not written: {e}", file.display());
        }
    }

    /// Message about the recordings cut by a previous closing, given once.
    pub fn take_unfinished_recordings(&self) -> Option<String> {
        let file = self.unfinished_recordings();
        let text = std::fs::read_to_string(&file).ok()?;
        if let Err(e) = std::fs::remove_file(&file) {
            log::warn!("{} not removed: {e}", file.display());
        }
        let paths: Vec<_> = text.lines().filter(|l| !l.is_empty()).collect();
        (!paths.is_empty()).then(|| t!("project.recordings.unfinished", paths = paths.join(", ")))
    }

    fn remember_path(&self, path: Option<&Path>) {
        let f = self.file_path();
        match path {
            Some(c) => {
                // Absolute: the next launch may start from another folder.
                let c = std::path::absolute(c).unwrap_or_else(|_| c.to_path_buf());
                let _ = std::fs::write(f, c.to_string_lossy().as_bytes());
            }
            None => {
                let _ = std::fs::remove_file(f);
            }
        }
    }

    /// Reloads the autosave; failing that (first launch), the example. A recovered session that
    /// differs from its file is [`Project::modified`], and the message says so. An unreadable
    /// autosave (format from another version, damaged file) is not overwritten: it is renamed
    /// to `autosave.invalid-<timestamp>.projekt`, the example is loaded, and the returned
    /// message is to be shown in the status bar. While another instance owns the session, this one
    /// starts like a first launch.
    pub fn load_session(&self) -> (Project, Option<String>) {
        if matches!(self.session, Session::Elsewhere { .. }) {
            return (Project::demo(), None);
        }
        match self.read_session() {
            Ok(None) => (Project::demo(), None),
            Ok(Some((graph, path))) => {
                let project = Project::recovered(graph, path);
                let message = project
                    .path
                    .as_ref()
                    .filter(|_| project.modified())
                    .map(|p| t!("project.session.recovered", path = p.display()));
                (project, message)
            }
            Err(message) => (Project::demo(), Some(message)),
        }
    }

    /// Launch with a document given on the command line: the session copy of the previous run is
    /// never overwritten unread. Same file: its unsaved work is recovered into `opened`. Another
    /// document: its unsaved work is moved to a file of its own, and the message gives the path.
    /// Nothing unsaved: `opened` as is.
    pub fn session_before(&self, opened: Project) -> (Project, Option<String>) {
        // The session belongs to a running instance: nothing to recover, nothing to move.
        if matches!(self.session, Session::Elsewhere { .. }) {
            return (opened, None);
        }
        let (graph, path) = match self.read_session() {
            Ok(Some(session)) => session,
            Ok(None) => return (opened, None),
            Err(message) => return (opened, Some(message)),
        };
        if let (Some(session), Some(file)) = (path.as_deref(), opened.path.as_deref())
            && same_target(session, file)
        {
            let recovered = Project::recovered(graph, opened.path.clone());
            if !recovered.modified() {
                return (opened, None);
            }
            let message = t!("project.session.recovered", path = file.display());
            return (recovered, Some(message));
        }
        if !Project::recovered(graph.clone(), path.clone()).modified() {
            return (opened, None);
        }
        let copy = self.new_session_copy("");
        let message = match write_session_copy(&copy, &graph.to_json(), path.as_deref()) {
            Ok(()) => {
                // Moved, not copied: the autosave is then free to hold the document just opened.
                let _ = std::fs::remove_file(self.autosave());
                t!("project.session.set_aside_other", path = copy.display())
            }
            Err(cause) => t!("project.session.set_aside_other_failed", cause = cause),
        };
        (opened, Some(message))
    }

    /// The session copy of the previous run, read by the instance that owns it. `Ok(None)` without one. An unreadable one is
    /// set aside (renamed, never overwritten), and the message is the `Err`.
    fn read_session(&self) -> Result<Option<(Graph, Option<PathBuf>)>, String> {
        let autosave = self.autosave();
        let error = match std::fs::read_to_string(&autosave) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => e.to_string(),
            Ok(text) => match Graph::from_json(&text) {
                Ok(g) => {
                    let path = std::fs::read_to_string(self.file_path()).ok().map(PathBuf::from);
                    return Ok(Some((g, path)));
                }
                Err(e) => e.to_string(),
            },
        };
        let copy = self.folder.join(format!("autosave.invalid-{}.projekt", unix_timestamp()));
        Err(match std::fs::rename(&autosave, &copy) {
            Ok(()) => t!("project.session.set_aside", error = error, path = copy.display()),
            Err(e) => t!("project.session.set_aside_failed", error = error, cause = e),
        })
    }

    /// Removes the temporary files that a run which ended abruptly left in the configuration
    /// folder and in the scene drafts folder. Only files named like [`write`] names them, and only
    /// those older than `min_age`: a write lasts a moment, so an older one belongs to no running
    /// instance. Other files are never touched.
    pub fn remove_stale_temporary_files(&self, min_age: std::time::Duration) {
        for folder in [self.folder.clone(), self.folder.join("scene-drafts")] {
            let Ok(entries) = std::fs::read_dir(&folder) else { continue };
            for entry in entries.flatten() {
                let temporary = entry.file_name().to_str().is_some_and(is_temporary_name);
                let file = entry.file_type().is_ok_and(|t| t.is_file());
                let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age >= min_age);
                if temporary && file && old {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
}

/// Name given to a temporary file by [`write`]: `<file name>.<process>-<counter>.tmp`.
fn is_temporary_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".tmp") else { return false };
    let Some((head, counter)) = stem.rsplit_once('.') else { return false };
    let Some((process, count)) = counter.split_once('-') else { return false };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    !head.is_empty() && digits(process) && digits(count)
}

fn unix_timestamp() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::master::Remote;
    use projekt_graph::{Ableton, Command, History, ParamValue};
    use projekt_link::Control;
    use std::collections::BTreeMap;

    fn temp_folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn demo_is_valid_and_complete() {
        let p = Project::demo();
        let g = p.history.graph();
        let kinds: Vec<&str> = g.nodes().map(|n| n.kind.as_str()).collect();
        for k in ["texture.noise", "texture.shader", "texture.mix", "output.screen"] {
            assert!(kinds.contains(&k), "{k} missing");
        }
        assert_eq!(g.links().count(), 4);
    }

    #[test]
    fn save_then_open_gives_back_the_same_graph() {
        let d = temp_folder("file");
        let path = d.join("a.projekt");
        let mut p = Project::demo();
        let n = p.history.graph().nodes().find(|n| n.kind == "texture.mix").unwrap().id;
        p.history.apply(Command::SetParam { node: n, param: "factor".into(), value: ParamValue::Float(0.25) }).unwrap();
        assert!(p.modified());
        p.save_under(&path).unwrap();
        assert!(!p.modified());
        let q = Project::open(&path).unwrap();
        assert_eq!(q.history.graph(), p.history.graph());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn missing_launch_path_is_created_once_without_autosave_write() {
        let d = temp_folder("new-path");
        let path = d.join("sub").join("new.projekt");
        let c = Configuration::at(d.join("config"));
        let mut p = Project::open_or_create(&path).unwrap();
        assert!(path.exists(), "the file exists from launch");
        assert_eq!(p.path.as_deref(), Some(path.as_path()));
        assert!(!p.modified());
        let created = std::fs::read_to_string(&path).unwrap();
        p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [1.0, 2.0], name: None }).unwrap();
        assert!(p.needs_autosave());
        p.write_autosave(&c).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), created, "autosave does not touch the user's file");
        assert!(c.autosave().exists(), "the session copy is written");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn autosave_never_modifies_the_open_file() {
        let d = temp_folder("autosave-open-file");
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join("a.projekt");
        let original = Project::demo().history.graph().to_json();
        std::fs::write(&path, &original).unwrap();
        let c = Configuration::at(d.join("config"));
        let mut p = Project::open(&path).unwrap();
        p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [1.0, 2.0], name: None }).unwrap();
        p.write_autosave(&c).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original, "the user's file is intact");
        assert!(p.modified(), "the change stays unsaved");
        let (session, _) = c.load_session();
        assert_eq!(session.history.graph(), p.history.graph(), "the session keeps the change");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn ctrl_s_and_save_project_write_the_open_file() {
        let d = temp_folder("ctrl-s");
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join("a.projekt");
        std::fs::write(&path, "old content").unwrap();
        let mut current = Project::from_graph(Project::demo().history.graph().clone(), Some(path.clone()));
        current.history.apply(Command::AddNode { kind: "texture.color".into(), position: [1.0, 2.0], name: None }).unwrap();
        let mut main = None;
        save_document(&mut current, &mut main, None).unwrap();
        assert_eq!(Project::open(&path).unwrap().history.graph(), current.history.graph());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn save_document_writes_the_given_path_or_the_project_one() {
        let d = temp_folder("save-document");
        let mut current = Project::empty();
        let mut main = None;
        assert!(save_document(&mut current, &mut main, None).is_err(), "without a file, a path is required");
        let a = d.join("a.projekt");
        assert_eq!(save_document(&mut current, &mut main, Some(&a)).unwrap(), a);
        assert_eq!(current.path.as_deref(), Some(a.as_path()));
        assert!(a.exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn session_is_reloaded_and_the_demo_serves_on_first_launch() {
        let d = temp_folder("session");
        let c = Configuration::at(d.clone());
        let (mut p, warning) = c.load_session();
        assert!(warning.is_none());
        assert!(p.path.is_none());
        let id = p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [1.0, 2.0], name: None }).unwrap();
        assert!(p.needs_autosave());
        p.write_autosave(&c).unwrap();
        assert!(!p.needs_autosave());
        let (q, warning) = c.load_session();
        assert!(warning.is_none());
        assert!(q.history.graph().node(id.created.unwrap()).is_some());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn unreadable_session_is_set_aside_and_reported() {
        let d = temp_folder("unreadable-session");
        std::fs::create_dir_all(&d).unwrap();
        let c = Configuration::at(d.clone());
        std::fs::write(c.autosave(), "{ format from another version").unwrap();
        let (p, warning) = c.load_session();
        assert!(warning.unwrap().contains("illisible"));
        assert_eq!(p.history.graph(), Project::demo().history.graph());
        assert!(!c.autosave().exists());
        let copies: Vec<String> = std::fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("autosave.invalid-"))
            .collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(std::fs::read_to_string(d.join(&copies[0])).unwrap(), "{ format from another version");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn undoing_back_to_the_saved_state_makes_it_unmodified() {
        let d = temp_folder("modified");
        let path = d.join("a.projekt");
        let mut p = Project::demo();
        p.save_under(&path).unwrap();
        assert!(!p.modified());
        let n = p.history.graph().nodes().find(|n| n.kind == "texture.mix").unwrap().id;
        p.history.apply(Command::SetParam { node: n, param: "factor".into(), value: ParamValue::Float(0.25) }).unwrap();
        assert!(p.modified());
        p.history.undo().unwrap();
        assert!(!p.modified());
        // An undone add leaves the id counter advanced, but the content is the same.
        p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
        assert!(p.modified());
        p.history.undo().unwrap();
        assert!(!p.modified());
        p.history.redo().unwrap();
        assert!(p.modified());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn project_resolution_counts_as_a_modification() {
        let mut p = Project::demo();
        // The demo, saved before the setting, keeps the resolution it was designed with.
        assert_eq!(p.history.graph().resolution(), projekt_graph::resolution::LEGACY_RESOLUTION);
        assert_eq!(Project::empty().history.graph().resolution(), projekt_graph::resolution::DEFAULT_PROJECT_RESOLUTION);
        assert!(!p.modified());
        p.history.apply(Command::SetResolution { resolution: [1920, 1080] }).unwrap();
        assert!(p.modified());
        p.history.undo().unwrap();
        assert!(!p.modified());
    }

    #[test]
    fn ableton_settings_are_saved_and_old_files_load() {
        let d = temp_folder("ableton");
        let path = d.join("a.projekt");
        // A file from before the Ableton settings (no `ableton` field) loads as is.
        let old = Project::demo();
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(&path, old.history.graph().to_json()).unwrap();
        let mut p = Project::open(&path).unwrap();
        assert!(p.history.graph().ableton().is_empty());
        assert!(!p.modified());

        let settings = projekt_graph::Ableton {
            scenes: vec!["intro.projekt".into(), "drop.projekt".into()],
            slot_names: [(1, "Kick".to_string())].into_iter().collect(),
        };
        p.history.apply(Command::SetAbleton { ableton: settings.clone() }).unwrap();
        assert!(p.modified(), "an Ableton setting is a modification");
        p.save_under(&path).unwrap();
        assert!(!p.modified());
        let q = Project::open(&path).unwrap();
        assert_eq!(q.history.graph().ableton(), &settings);
        assert_eq!(q.history.graph().ableton().scene(2), Some("drop.projekt"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn invalid_file_is_rejected() {
        let d = temp_folder("invalid");
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("x.projekt");
        std::fs::write(&f, "not json").unwrap();
        assert!(Project::open(&f).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    /// Graph whose main project scene table is `scenes`.
    fn main_graph(scenes: &[&str]) -> Graph {
        let table = Ableton {
            scenes: scenes.iter().map(|s| s.to_string()).collect(),
            slot_names: BTreeMap::from([(1, "Kick".to_string())]),
        };
        let mut h = History::new(Graph::new());
        h.apply(Command::SetAbleton { ableton: table }).unwrap();
        h.graph().clone()
    }

    fn scene_empty() -> Graph {
        Graph::new()
    }

    #[test]
    fn two_scene_loads_keep_the_main_project() {
        let folder = PathBuf::from("/project");
        let mut current = Project::from_graph(main_graph(&["scenes/intro.projekt", "scenes/drop.projekt"]), Some(folder.join("main.projekt")));
        let mut main = None;

        put_scene(&mut current, &mut main, Project::from_graph(scene_empty(), Some(folder.join("scenes/intro.projekt"))));
        assert_eq!(current.path, Some(folder.join("scenes/intro.projekt")));
        let p = main.as_ref().expect("main project set aside");
        assert_eq!(p.path, Some(folder.join("main.projekt")));
        assert_eq!(p.history.graph().ableton().scenes.len(), 2);

        // Second load: the main project's table and path are those of the first.
        put_scene(&mut current, &mut main, Project::from_graph(scene_empty(), Some(folder.join("scenes/drop.projekt"))));
        assert_eq!(current.path, Some(folder.join("scenes/drop.projekt")));
        let p = main.as_ref().unwrap();
        assert_eq!(p.path, Some(folder.join("main.projekt")));
        assert_eq!(p.history.graph().ableton().scenes, ["scenes/intro.projekt", "scenes/drop.projekt"]);
        assert_eq!(p.history.graph().ableton().slot_names.get(&1).map(String::as_str), Some("Kick"));
        assert!(!p.modified(), "the main project was not touched by the loads");

        // The Master's « scene » command stays valid after two loads.
        let mut remote = Remote::default();
        let effect = remote.process(
            Control::Scene(2),
            p.history.graph().ableton(),
            p.path.as_deref().and_then(Path::parent),
            false,
        );
        assert_eq!(effect, Some(crate::master::Effect::Scene { number: 2, path: folder.join("scenes/drop.projekt") }));
    }

    #[test]
    fn edits_during_a_scene_go_into_the_scene() {
        let folder = PathBuf::from("/project");
        let mut current = Project::from_graph(main_graph(&["scenes/intro.projekt"]), Some(folder.join("main.projekt")));
        let mut main = None;
        put_scene(&mut current, &mut main, Project::from_graph(scene_empty(), Some(folder.join("scenes/intro.projekt"))));

        current
            .history
            .apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None })
            .unwrap();
        assert!(current.modified(), "the edit is in the scene");
        assert!(!main.as_ref().unwrap().modified(), "not in the main project");
        assert_eq!(current.path, Some(folder.join("scenes/intro.projekt")), "saving writes the scene");
    }

    #[test]
    fn added_note_makes_the_project_modified() {
        use projekt_graph::{Comment, CommentKind};
        let mut p = Project::empty();
        assert!(!p.modified());
        p.history.apply(Command::AddComment { comment: Comment::new(CommentKind::Note, [0.0, 0.0], [200.0, 80.0]) }).unwrap();
        assert!(p.modified(), "a note added must ask before being discarded");
        p.history.undo().unwrap();
        assert!(!p.modified(), "undoing back to the saved state");
    }

    #[test]
    fn edited_frame_makes_the_project_modified() {
        use projekt_graph::{Comment, CommentKind};
        let d = temp_folder("frame");
        let path = d.join("a.projekt");
        let mut p = Project::empty();
        p.history.apply(Command::AddComment { comment: Comment::new(CommentKind::Frame, [0.0, 0.0], [400.0, 300.0]) }).unwrap();
        p.save_under(&path).unwrap();
        assert!(!p.modified());
        let mut c = p.history.graph().comments().next().unwrap().clone();
        c.title = "Intro".into();
        p.history.apply(Command::UpdateComment { comment: c }).unwrap();
        assert!(p.modified(), "a renamed frame");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn added_panel_makes_the_project_modified() {
        let mut p = Project::empty();
        p.history.apply(Command::AddPanel { panel: projekt_graph::Panel::new("Live", 4) }).unwrap();
        assert!(p.modified(), "a control panel added");
    }

    fn add_color(p: &mut Project) {
        p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [1.0, 2.0], name: None }).unwrap();
    }

    /// Writes `a.projekt`, edits it without saving, and leaves the edit in the session copy.
    fn unsaved_session(folder: &Path) -> (Configuration, PathBuf, Graph) {
        std::fs::create_dir_all(folder).unwrap();
        let file = folder.join("a.projekt");
        std::fs::write(&file, DEMO).unwrap();
        let c = Configuration::at(folder.join("config"));
        let mut p = Project::open(&file).unwrap();
        add_color(&mut p);
        p.write_autosave(&c).unwrap();
        (c, file, p.history.graph().clone())
    }

    #[test]
    fn recovered_session_differing_from_its_file_is_modified() {
        let d = temp_folder("recovered-differs");
        let (c, file, draft) = unsaved_session(&d);
        let (p, warning) = c.load_session();
        assert!(p.modified(), "the file does not hold the recovered changes");
        assert!(warning.expect("recovery reported").contains(&file.display().to_string()));
        assert_eq!(p.history.graph(), &draft);
        assert_eq!(p.path.as_deref(), Some(file.as_path()), "Save and Save as stay possible");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), DEMO, "the user's file is never rewritten");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn recovered_session_identical_to_its_file_is_not_modified() {
        let d = temp_folder("recovered-identical");
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("a.projekt");
        std::fs::write(&file, DEMO).unwrap();
        let c = Configuration::at(d.join("config"));
        Project::open(&file).unwrap().write_autosave(&c).unwrap();
        let (p, warning) = c.load_session();
        assert!(!p.modified());
        assert!(warning.is_none(), "{warning:?}");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn recovered_session_with_a_missing_or_unreadable_file_is_modified() {
        let d = temp_folder("recovered-missing");
        let (c, file, _) = unsaved_session(&d);
        for content in [Some("not a project"), None] {
            match content {
                Some(text) => std::fs::write(&file, text).unwrap(),
                None => std::fs::remove_file(&file).unwrap(),
            }
            let (p, warning) = c.load_session();
            assert!(p.modified(), "{content:?}");
            assert!(warning.is_some(), "{content:?}");
            assert_eq!(std::fs::read_to_string(&file).ok().as_deref(), content);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn recovered_session_without_a_file_is_modified_only_if_it_holds_work() {
        let d = temp_folder("recovered-no-file");
        let c = Configuration::at(d.clone());
        for mut p in [Project::empty(), Project::demo()] {
            p.write_autosave(&c).unwrap();
            assert!(!c.load_session().0.modified(), "nothing to lose");
            add_color(&mut p);
            p.write_autosave(&c).unwrap();
            assert!(c.load_session().0.modified(), "work that only exists in the session copy");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// Main project `main.projekt` set aside, scene `scenes/intro.projekt` loaded, with two
    /// graphs that cannot be mistaken for one another.
    fn scene_loaded(folder: &Path) -> (Project, Option<Project>, PathBuf, PathBuf) {
        std::fs::create_dir_all(folder.join("scenes")).unwrap();
        let main_file = folder.join("main.projekt");
        let scene_file = folder.join("scenes/intro.projekt");
        let mut current = Project::from_graph(main_graph(&["scenes/intro.projekt"]), None);
        current.save_under(&main_file).unwrap();
        let mut scene = Project::empty();
        add_color(&mut scene);
        scene.save_under(&scene_file).unwrap();
        let mut main = None;
        put_scene(&mut current, &mut main, Project::from_graph(scene.history.graph().clone(), Some(scene_file.clone())));
        (current, main, main_file, scene_file)
    }

    #[test]
    fn a_scene_is_never_saved_over_the_main_project() {
        let d = temp_folder("scene-over-main");
        let (mut current, mut main, main_file, scene_file) = scene_loaded(&d);
        let (main_bytes, scene_bytes) = (std::fs::read(&main_file).unwrap(), std::fs::read(&scene_file).unwrap());
        assert_ne!(main_bytes, scene_bytes);
        // Both documents hold unsaved changes: the refusal comes before any write.
        add_color(&mut current);
        add_color(main.as_mut().unwrap());

        let mut targets = vec![main_file.clone(), d.join("scenes/../main.projekt")];
        #[cfg(unix)]
        {
            let link = d.join("link.projekt");
            std::os::unix::fs::symlink(&main_file, &link).unwrap();
            targets.push(link);
        }
        #[cfg(windows)]
        targets.push(d.join("MAIN.PROJEKT"));
        for target in targets {
            let refusal = save_document(&mut current, &mut main, Some(&target));
            assert!(refusal.is_err(), "{}", target.display());
            assert_eq!(std::fs::read(&main_file).unwrap(), main_bytes, "{}", target.display());
            assert_eq!(std::fs::read(&scene_file).unwrap(), scene_bytes, "{}", target.display());
        }
        assert!(current.modified() && main.as_ref().unwrap().modified());
        assert_eq!(current.path.as_deref(), Some(scene_file.as_path()));

        // The scene is still saved into its own file or a new copy.
        save_document(&mut current, &mut main, None).unwrap();
        assert_eq!(Project::open(&scene_file).unwrap().history.graph(), current.history.graph());
        let copy = d.join("copy.projekt");
        assert_eq!(save_document(&mut current, &mut main, Some(&copy)).unwrap(), copy);
        assert_eq!(Project::open(&main_file).unwrap().history.graph(), main.as_ref().unwrap().history.graph());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_failed_main_project_write_is_not_a_success() {
        let d = temp_folder("main-write-fails");
        let (mut current, mut main, main_file, scene_file) = scene_loaded(&d);
        let scene_bytes = std::fs::read(&scene_file).unwrap();
        add_color(&mut current);
        add_color(main.as_mut().unwrap());
        // A folder in place of the file makes the write fail.
        std::fs::remove_file(&main_file).unwrap();
        std::fs::create_dir(&main_file).unwrap();
        assert!(save_document(&mut current, &mut main, None).is_err());
        assert!(current.modified() && main.as_ref().unwrap().modified());
        assert_eq!(std::fs::read(&scene_file).unwrap(), scene_bytes);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn save_modified_writes_only_what_changed_and_stops_on_a_failure() {
        let d = temp_folder("save-modified");
        let (mut current, mut main, main_file, scene_file) = scene_loaded(&d);
        assert_eq!(save_modified(&mut current, &mut main).unwrap(), Vec::<PathBuf>::new());
        add_color(&mut current);
        assert_eq!(save_modified(&mut current, &mut main).unwrap(), [scene_file.clone()], "the scene alone");
        add_color(main.as_mut().unwrap());
        assert_eq!(save_modified(&mut current, &mut main).unwrap(), [main_file], "the main project alone");
        assert!(!current.modified() && !main.as_ref().unwrap().modified());
        add_color(&mut current);
        std::fs::remove_file(&scene_file).unwrap();
        std::fs::create_dir(&scene_file).unwrap();
        assert!(save_modified(&mut current, &mut main).is_err());
        assert!(current.modified(), "still to be saved");
        let mut untitled = Project::empty();
        add_color(&mut untitled);
        assert!(save_modified(&mut untitled, &mut None).is_err(), "no file to write to");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_scene_draft_survives_a_crash_without_touching_any_other_file() {
        let d = temp_folder("scene-draft");
        let c = Configuration::at(d.join("config"));
        let (mut current, main, main_file, scene_file) = scene_loaded(&d);
        let bytes = std::fs::read(&scene_file).unwrap();
        let mut drafts = SceneDrafts::new(&c);
        drafts.follow(Some(&current), Some(&main_file), true).unwrap();
        assert!(drafts.files().is_empty(), "nothing to protect yet");
        add_color(&mut current);
        drafts.follow(Some(&current), Some(&main_file), false).unwrap();
        assert!(drafts.files().is_empty(), "not written before its time");
        drafts.follow(Some(&current), Some(&main_file), true).unwrap();
        assert_eq!(std::fs::read(&scene_file).unwrap(), bytes, "the scene file is intact");
        assert!(!c.autosave().exists(), "nor the autosave of the main project");

        // Next run, after a crash.
        drop(drafts);
        let mut next = SceneDrafts::new(&c);
        assert!(next.find(Some(&d.join("other.projekt")), None).is_empty(), "another project");
        assert_eq!(next.find(None, Some(&scene_file)).len(), 1, "found from the scene too");
        let found = next.find(main.as_ref().unwrap().path.as_deref(), None);
        assert_eq!(found.len(), 1);
        let mut recovered = found[0].project();
        assert!(recovered.modified());
        assert_eq!(recovered.path.as_deref(), Some(scene_file.as_path()));
        assert_eq!(recovered.history.graph().nodes().count(), current.history.graph().nodes().count());
        next.adopt(&found[0]);
        next.follow(Some(&recovered), Some(&main_file), true).unwrap();
        assert_eq!(next.files().len(), 1, "the same file goes on");
        recovered.save_under(&scene_file).unwrap();
        next.follow(Some(&recovered), Some(&main_file), false).unwrap();
        assert!(next.files().is_empty(), "removed once saved");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn scene_drafts_are_kept_apart_and_removed_when_given_up() {
        let d = temp_folder("scene-drafts-many");
        let c = Configuration::at(d.join("config"));
        let main = d.join("main.projekt");
        let scene = |i: usize| {
            let mut p = Project::from_graph(Graph::new(), Some(d.join(format!("scene-{i}.projekt"))));
            add_color(&mut p);
            p
        };
        let mut notices = vec![];
        for i in 0..MAX_SCENE_DRAFTS + 3 {
            notices.extend(SceneDrafts::new(&c).follow(Some(&scene(i)), Some(&main), true).unwrap());
        }
        // Unanswered work is never deleted beyond the limit, and the notice names the folder.
        let folder = c.folder().join("scene-drafts").display().to_string();
        assert!(!notices.is_empty() && notices.iter().all(|n| n.contains(&folder)), "{notices:?}");
        // Within one run, the notice comes once.
        let mut run = SceneDrafts::new(&c);
        let mut current = scene(MAX_SCENE_DRAFTS + 3);
        assert!(run.follow(Some(&current), Some(&main), true).unwrap().is_some());
        add_color(&mut current);
        assert!(run.follow(Some(&current), Some(&main), true).unwrap().is_none(), "once per run");
        drop(run);
        let drafts = SceneDrafts::new(&c);
        assert_eq!(drafts.find(Some(&main), None).len(), MAX_SCENE_DRAFTS + 4);
        let first = d.join("scene-0.projekt");
        let waiting = drafts.find(None, Some(&first));
        assert_eq!(waiting.len(), 1);
        drafts.discard(&waiting[0]);
        assert!(drafts.find(None, Some(&first)).is_empty());
        assert_eq!(drafts.find(Some(&main), None).len(), MAX_SCENE_DRAFTS + 3);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_draft_without_work_goes_beyond_the_limit_and_one_with_work_stays() {
        let d = temp_folder("scene-drafts-idle");
        let c = Configuration::at(d.join("config"));
        let main = d.join("main.projekt");
        let folder = c.folder().join("scene-drafts");
        std::fs::create_dir_all(&folder).unwrap();
        // The oldest draft: its scene holds exactly what the draft holds, so nothing is unsaved.
        let idle_scene = d.join("idle.projekt");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(&idle_scene, Graph::new().to_json()).unwrap();
        let idle = DraftFile { scene: idle_scene.clone(), main: Some(main.clone()), graph: Graph::new().to_json() };
        let idle_file = folder.join("0000000000000001-idle.json");
        std::fs::write(&idle_file, serde_json::to_string(&idle).unwrap()).unwrap();
        for i in 0..MAX_SCENE_DRAFTS + 1 {
            let mut p = Project::from_graph(Graph::new(), Some(d.join(format!("scene-{i}.projekt"))));
            add_color(&mut p);
            SceneDrafts::new(&c).follow(Some(&p), Some(&main), true).unwrap();
        }
        assert!(!idle_file.exists(), "a draft without unsaved work is removed");
        assert_eq!(SceneDrafts::new(&c).find(Some(&main), None).len(), MAX_SCENE_DRAFTS + 1, "every draft with work is kept");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_drafts_of_a_running_instance_are_left_alone() {
        let d = temp_folder("scene-drafts-alive");
        let c = Configuration::at(d.join("config"));
        let (mut current, _, main_file, scene_file) = scene_loaded(&d);
        add_color(&mut current);
        let mut first = SceneDrafts::new(&c);
        first.follow(Some(&current), Some(&main_file), true).unwrap();
        let file = first.files()[0].clone();
        let bytes = std::fs::read(&file).unwrap();

        let second = SceneDrafts::new(&c);
        assert!(second.find(Some(&main_file), None).is_empty(), "not offered");
        assert!(second.find(None, Some(&scene_file)).is_empty());
        // Nothing unsaved any more according to the scene file: still not ours to remove.
        current.save_under(&scene_file).unwrap();
        assert!(second.find(Some(&main_file), None).is_empty());
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
        add_color(&mut current);
        first.follow(Some(&current), Some(&main_file), true).unwrap();
        let bytes = std::fs::read(&file).unwrap();

        // The first instance ends without saving.
        drop(first);
        let mut second = second;
        let found = second.find(Some(&main_file), None);
        assert_eq!(found.len(), 1);
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
        second.adopt(&found[0]);
        assert!(SceneDrafts::new(&c).find(Some(&main_file), None).is_empty(), "now the second one's");
        assert_eq!(std::fs::read(&second.files()[0]).unwrap(), bytes);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_declined_draft_of_an_unknown_owner_stays_but_is_not_offered_again() {
        let d = temp_folder("scene-drafts-unknown");
        let c = Configuration::at(d.join("config"));
        let (mut current, _, main_file, _) = scene_loaded(&d);
        add_color(&mut current);
        let mut unlocked = SceneDrafts::new(&c);
        unlocked.run.push_str(UNLOCKED);
        unlocked.follow(Some(&current), Some(&main_file), true).unwrap();
        let file = unlocked.files()[0].clone();
        let bytes = std::fs::read(&file).unwrap();

        let next = SceneDrafts::new(&c);
        let found = next.find(Some(&main_file), None);
        assert_eq!(found.len(), 1);
        next.discard(&found[0]);
        assert_eq!(std::fs::read(&file).unwrap(), bytes, "never deleted");
        assert!(next.find(Some(&main_file), None).is_empty());
        assert!(SceneDrafts::new(&c).find(Some(&main_file), None).is_empty(), "nor by a later run");

        // Its owner was running after all: its new work was never declined.
        add_color(&mut current);
        unlocked.follow(Some(&current), Some(&main_file), true).unwrap();
        assert_eq!(SceneDrafts::new(&c).find(Some(&main_file), None).len(), 1);
        unlocked.abandon();
        assert_eq!(std::fs::read_dir(c.folder().join("scene-drafts")).unwrap().count(), 0, "the mark goes with the draft");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_graphs_are_compared_once_per_revision() {
        let d = temp_folder("modified-memo");
        let c = Configuration::at(d.join("config"));
        let (mut current, _, main_file, scene_file) = scene_loaded(&d);
        add_color(&mut current);
        let mut drafts = SceneDrafts::new(&c);
        drafts.follow(Some(&current), Some(&main_file), true).unwrap();
        // A comparison made now would find no difference and remove the draft.
        let reference = current.saved.replace(current.history.graph().clone());
        drafts.follow(Some(&current), Some(&main_file), false).unwrap();
        assert_eq!(drafts.files().len(), 1, "same revision: not compared again");
        current.saved = reference;
        // A new revision and a save are both seen at once.
        current.history.undo().unwrap();
        assert!(!current.modified());
        add_color(&mut current);
        assert!(current.modified());
        current.save_under(&scene_file).unwrap();
        assert!(!current.modified());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn unfinished_recordings_are_told_once() {
        let d = temp_folder("unfinished-recordings");
        let c = Configuration::at(d.join("config"));
        c.remember_unfinished_recordings(&[]);
        assert!(!c.unfinished_recordings().exists());
        let paths = [d.join("a.mp4"), d.join("b.mov")];
        c.remember_unfinished_recordings(&paths[..1]);
        c.remember_unfinished_recordings(&paths[1..]);
        let message = c.take_unfinished_recordings().unwrap();
        assert!(paths.iter().all(|p| message.contains(&p.display().to_string())), "{message}");
        assert!(!c.unfinished_recordings().exists());
        assert!(c.take_unfinished_recordings().is_none());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_second_instance_leaves_the_session_of_the_first_alone() {
        let d = temp_folder("session-two-instances");
        let (_, file, draft) = unsaved_session(&d);
        let mut first = Configuration::at(d.join("config"));
        assert!(first.claim_session().is_none());
        let autosave = std::fs::read(first.autosave()).unwrap();
        let path = std::fs::read(d.join("config/path.txt")).unwrap();

        let mut second = Configuration::at(d.join("config"));
        assert!(second.claim_session().is_some());
        let other = d.join("b.projekt");
        Project::empty().save_under(&other).unwrap();
        let (mut p, _) = second.session_before(Project::open(&other).unwrap());
        add_color(&mut p);
        p.write_autosave(&second).unwrap();
        assert_eq!(Graph::from_json(&std::fs::read_to_string(second.autosave()).unwrap()).unwrap(), *p.history.graph());
        p.write_discarded_autosave(&second).unwrap();
        second.remove_own_session_copy();
        assert!(!second.autosave().exists());
        assert_eq!(std::fs::read(first.autosave()).unwrap(), autosave);
        assert_eq!(std::fs::read(d.join("config/path.txt")).unwrap(), path);

        // Once the first one has ended, the next launch recovers its work.
        drop(first);
        let mut next = Configuration::at(d.join("config"));
        assert!(next.claim_session().is_none());
        let (recovered, _) = next.session_before(Project::open(&file).unwrap());
        assert_eq!(recovered.history.graph(), &draft);
        let _ = std::fs::remove_dir_all(d);
    }

    /// Files `session-*` of the configuration folder whose name ends with `end`.
    fn session_files(c: &Configuration, end: &str) -> Vec<PathBuf> {
        let named = |p: &PathBuf| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("session-") && n.ends_with(end));
        std::fs::read_dir(c.folder()).unwrap().flatten().map(|e| e.path()).filter(named).collect()
    }

    #[test]
    fn the_copy_of_an_ended_second_instance_is_offered_again() {
        let d = temp_folder("session-copy-offered");
        let (_, file, _) = unsaved_session(&d);
        let mut first = Configuration::at(d.join("config"));
        assert!(first.claim_session().is_none());
        let mut second = Configuration::at(d.join("config"));
        assert!(second.claim_session().is_some());
        let mut p = Project::open(&file).unwrap();
        add_color(&mut p);
        add_color(&mut p);
        p.write_autosave(&second).unwrap();
        let bytes = std::fs::read(second.autosave()).unwrap();
        assert!(first.session_copies().is_empty(), "its instance is running");
        assert!(second.session_copies().is_empty(), "nor its own");
        assert_eq!(std::fs::read(second.autosave()).unwrap(), bytes);

        // The second instance crashes: nothing goes before an answer.
        drop(second);
        for _ in 0..2 {
            let found = first.session_copies();
            assert_eq!(found.len(), 1);
            let recovered = found[0].project();
            assert!(recovered.modified());
            assert_eq!(recovered.path.as_deref(), Some(file.as_path()), "tied to its file");
            assert_eq!(recovered.history.graph(), p.history.graph());
            assert_eq!(std::fs::read(&found[0].file).unwrap(), bytes);
        }
        first.settle_session_copy(&first.session_copies()[0]);
        assert!(session_files(&first, "").is_empty(), "the copy, its path and its lock");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), DEMO, "the user's file is intact");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_session_copy_without_a_file_or_without_work() {
        let d = temp_folder("session-copy-untitled");
        let file = d.join("a.projekt");
        let mut first = Configuration::at(d.join("config"));
        assert!(first.claim_session().is_none());
        let mut second = Configuration::at(d.join("config"));
        second.claim_session();
        let mut p = Project::empty();
        add_color(&mut p);
        p.write_autosave(&second).unwrap();
        // The path follows the project, both ways.
        p.save_under(&file).unwrap();
        p.write_autosave(&second).unwrap();
        assert_eq!(session_files(&first, ".path").len(), 1);
        let mut untitled = Project::empty();
        add_color(&mut untitled);
        untitled.write_autosave(&second).unwrap();
        drop(second);
        let found = first.session_copies();
        assert_eq!(found.len(), 1);
        assert!(found[0].path.is_none() && found[0].project().modified());

        // A copy that holds what its file holds has nothing to offer.
        write_session_copy(&found[0].file, &p.history.graph().to_json(), Some(&file)).unwrap();
        assert!(first.session_copies().is_empty());
        assert!(session_files(&first, "").is_empty());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_settled_copy_of_an_unknown_owner_stays_but_is_not_offered_again() {
        let d = temp_folder("session-copy-unknown");
        let c = Configuration::at(d.join("config"));
        let copy = c.new_session_copy(UNLOCKED);
        let mut p = Project::empty();
        add_color(&mut p);
        write_session_copy(&copy, &p.history.graph().to_json(), None).unwrap();
        let bytes = std::fs::read(&copy).unwrap();
        c.settle_session_copy(&c.session_copies()[0]);
        assert!(c.session_copies().is_empty());
        assert_eq!(std::fs::read(&copy).unwrap(), bytes, "never deleted");
        // Its owner was running after all: its new work was never answered.
        add_color(&mut p);
        write_session_copy(&copy, &p.history.graph().to_json(), None).unwrap();
        assert_eq!(c.session_copies().len(), 1);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_second_instance_does_not_read_the_session_of_the_first() {
        let d = temp_folder("session-not-read");
        unsaved_session(&d);
        let mut first = Configuration::at(d.join("config"));
        assert!(first.claim_session().is_none());
        let mut second = Configuration::at(d.join("config"));
        second.claim_session();
        let (p, message) = second.load_session();
        assert_eq!(p.history.graph(), Project::demo().history.graph(), "like a first launch");
        assert!(p.path.is_none() && !p.modified() && message.is_none());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_lock_of_an_ended_run_goes_with_its_last_draft() {
        let d = temp_folder("scene-drafts-locks");
        let c = Configuration::at(d.join("config"));
        let (mut current, _, main_file, scene_file) = scene_loaded(&d);
        let locks = || {
            let entries = std::fs::read_dir(c.folder().join("scene-drafts")).unwrap().flatten();
            entries.filter(|e| e.path().extension().is_some_and(|x| x == "lock")).count()
        };
        add_color(&mut current);
        // A run that ended with its draft on disk.
        let crash = || SceneDrafts::new(&c).follow(Some(&current), Some(&main_file), true).unwrap();
        crash();
        assert_eq!(locks(), 1);
        let next = SceneDrafts::new(&c);
        next.discard(&next.find(Some(&main_file), None)[0]);
        assert_eq!(locks(), 0, "given up");

        crash();
        let mut next = SceneDrafts::new(&c);
        // Another draft of the same run keeps the lock.
        let file = next.files()[0].clone();
        let other = file.with_file_name(format!("0000000000000001-{}.json", run_of(&file).unwrap()));
        std::fs::copy(&file, &other).unwrap();
        let found = next.find(Some(&main_file), None);
        assert_eq!(found.len(), 2);
        next.discard(&found[0]);
        assert_eq!(locks(), 1, "one draft left");
        next.adopt(&found[1]);
        assert_eq!(locks(), 1, "only the lock of the new run");
        assert!(next.lock_file(&next.run).exists());
        next.abandon();
        drop(next);
        assert_eq!(locks(), 0);

        crash();
        std::fs::write(&scene_file, current.history.graph().to_json()).unwrap();
        assert!(SceneDrafts::new(&c).find(Some(&main_file), None).is_empty());
        assert_eq!(locks(), 0, "nothing unsaved any more");
        let _ = std::fs::remove_dir_all(d);
    }

    #[cfg(unix)]
    #[test]
    fn a_write_through_a_symbolic_link_keeps_the_link() {
        let d = temp_folder("write-link");
        std::fs::create_dir_all(d.join("links")).unwrap();
        let target = d.join("target.projekt");
        std::fs::write(&target, "old").unwrap();
        let link = d.join("links/link.projekt");
        std::os::unix::fs::symlink("../target.projekt", &link).unwrap();
        let dangling = d.join("links/dangling.projekt");
        std::os::unix::fs::symlink("../missing/new.projekt", &dangling).unwrap();
        for (link, target) in [(&link, &target), (&dangling, &d.join("missing/new.projekt"))] {
            write(link, "new").unwrap();
            assert!(std::fs::symlink_metadata(link).unwrap().is_symlink(), "{}", link.display());
            assert_eq!(std::fs::read_to_string(target).unwrap(), "new");
        }
        let looping = d.join("loop.projekt");
        std::os::unix::fs::symlink(&looping, &looping).unwrap();
        assert!(write(&looping, "new").is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn launching_with_a_document_keeps_the_unsaved_session_of_another_document() {
        let d = temp_folder("launch-other");
        let (c, file, draft) = unsaved_session(&d);
        let other = d.join("b.projekt");
        Project::empty().save_under(&other).unwrap();
        let (p, message) = c.session_before(Project::open(&other).unwrap());
        assert_eq!(p.path.as_deref(), Some(other.as_path()));
        assert!(!p.modified());
        let copies = session_files(&c, ".projekt");
        assert_eq!(copies.len(), 1, "{copies:?}");
        let message = message.expect("the set aside session is reported");
        assert!(message.contains(&copies[0].display().to_string()), "{message}");
        assert_eq!(Graph::from_json(&std::fs::read_to_string(&copies[0]).unwrap()).unwrap(), draft);
        assert!(!c.autosave().exists(), "the autosave is free for the document just opened");
        let offered = c.session_copies();
        assert_eq!(offered.len(), 1);
        assert_eq!(offered[0].path.as_deref(), Some(file.as_path()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), DEMO, "the user's file is intact");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn launching_with_the_same_document_recovers_its_unsaved_session() {
        let d = temp_folder("launch-same");
        let (c, file, draft) = unsaved_session(&d);
        let (p, message) = c.session_before(Project::open(&file).unwrap());
        assert!(p.modified());
        assert_eq!(p.history.graph(), &draft);
        assert!(message.expect("recovery reported").contains(&file.display().to_string()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), DEMO);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn discarded_changes_never_reach_the_session_copy() {
        let d = temp_folder("discarded-session");
        let (c, file, _) = unsaved_session(&d);
        let mut p = Project::open(&file).unwrap();
        add_color(&mut p);
        p.write_discarded_autosave(&c).unwrap();
        assert_eq!(std::fs::read_to_string(c.autosave()).unwrap(), DEMO, "what the file holds");
        let (session, message) = c.load_session();
        assert!(!session.modified() && message.is_none());
        let mut untitled = Project::empty();
        add_color(&mut untitled);
        untitled.write_discarded_autosave(&c).unwrap();
        assert_eq!(c.load_session().0.history.graph().nodes().count(), 0, "an empty session");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn only_stale_temporary_files_of_the_configuration_are_removed() {
        let d = temp_folder("stale-tmp");
        let c = Configuration::at(d.join("config"));
        std::fs::create_dir_all(c.folder().join("scene-drafts")).unwrap();
        let stale = [c.folder().join("autosave.projekt.4321-7.tmp"), c.folder().join("scene-drafts/0a1b.json.4321-8.tmp")];
        let kept = [c.folder().join("layout.txt"), c.folder().join("notes.tmp"), c.folder().join("x.projekt.abc-1.tmp")];
        for f in stale.iter().chain(&kept) {
            std::fs::write(f, "x").unwrap();
        }
        // A file this young may belong to a write in progress.
        c.remove_stale_temporary_files(std::time::Duration::from_secs(3600));
        assert!(stale.iter().all(|f| f.exists()));
        c.remove_stale_temporary_files(std::time::Duration::ZERO);
        assert!(stale.iter().all(|f| !f.exists()));
        assert!(kept.iter().all(|f| f.exists()), "only temporary files of Projekt go");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_write_does_not_share_its_temporary_file_with_a_neighbor() {
        let d = temp_folder("tmp-neighbor");
        std::fs::create_dir_all(&d).unwrap();
        // Temporary name that `a.txt` and `a.projekt` used to share.
        let neighbor = d.join("a.projekt.tmp");
        std::fs::write(&neighbor, "write in progress").unwrap();
        write(&d.join("a.txt"), "mine").unwrap();
        assert_eq!(std::fs::read_to_string(d.join("a.txt")).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(&neighbor).ok().as_deref(), Some("write in progress"));
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2, "no temporary file left behind");
        let _ = std::fs::remove_dir_all(d);
    }
}
