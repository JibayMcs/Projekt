//! Recent projects: the last projects opened or saved, most recent first. Stored in the
//! configuration folder (`recent.txt`, one path per line, the first line is the most recent).
//! A path that this format cannot hold faithfully (not valid UTF-8, or containing a line break)
//! is never remembered, see [`storable`].
//!
//! The logic (push to front, dedupe, cap, removal, path normalization) is pure and unit tested
//! at the end of the file. The row widget shared by the File menu and the empty state is in the
//! middle of it.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Sense, Stroke, vec2};
use projekt_i18n::t;

use crate::theme;

/// Maximum number of remembered projects.
pub const CAPACITY: usize = 10;

/// Width of the File > Recent projects submenu.
pub const MENU_WIDTH: f32 = 300.0;

/// Age beyond which the cached existence of a file is checked again.
const EXISTENCE_TTL: Duration = Duration::from_secs(1);

/// Side of the red cross that removes a row.
const CROSS: f32 = 14.0;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recent {
    entries: Vec<PathBuf>,
}

impl Recent {
    /// Reads the stored text. Blank lines and paths that are not [`storable`] are skipped;
    /// duplicates and entries beyond the cap are dropped (the first occurrence wins, so the
    /// file order is kept).
    pub fn from_text(text: &str) -> Self {
        let mut recent = Self::default();
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            if line.trim().is_empty() {
                continue;
            }
            let path = PathBuf::from(line);
            if storable(&path) && recent.position(&path).is_none() && recent.entries.len() < CAPACITY {
                recent.entries.push(path);
            }
        }
        recent
    }

    /// Stored text: one path per line, most recent first.
    pub fn to_text(&self) -> String {
        self.entries
            .iter()
            .filter_map(|p| p.to_str())
            .map(|p| format!("{p}\n"))
            .collect()
    }

    /// Records a project opened or saved at `path` (relative paths are taken from `base`).
    /// It goes to the front; an earlier entry for the same file is replaced; the oldest
    /// entry is dropped beyond [`CAPACITY`]. A path that is not [`storable`] is ignored.
    pub fn push(&mut self, path: &Path, base: &Path) {
        let path = normalize(path, base);
        if !storable(&path) {
            return;
        }
        if let Some(i) = self.position(&path) {
            self.entries.remove(i);
        }
        self.entries.insert(0, path);
        self.entries.truncate(CAPACITY);
    }

    /// Removes one project from the list (the file itself is untouched). Returns `false` if it
    /// was not in the list.
    pub fn remove(&mut self, path: &Path) -> bool {
        match self.position(path) {
            Some(i) => {
                self.entries.remove(i);
                true
            }
            None => false,
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Projects, most recent first.
    pub fn entries(&self) -> &[PathBuf] {
        &self.entries
    }

    fn position(&self, path: &Path) -> Option<usize> {
        self.entries.iter().position(|e| same_path(e, path))
    }
}

/// True if `path` can be written to `recent.txt` and read back unchanged: valid UTF-8, without
/// any line break.
pub fn storable(path: &Path) -> bool {
    path.to_str().is_some_and(|s| !s.contains(['\n', '\r']))
}

/// Cached existence of the files of the recent list: the lists are redrawn at every frame, the
/// file system is asked at most once per second for each path.
#[derive(Debug, Default)]
pub struct Existence {
    checked: HashMap<PathBuf, (bool, Instant)>,
}

impl Existence {
    /// True if `path` is a file, as of less than a second before `now`.
    pub fn is_file(&mut self, path: &Path, now: Instant) -> bool {
        self.cached(path, now, Path::is_file)
    }

    fn cached(&mut self, path: &Path, now: Instant, probe: impl FnOnce(&Path) -> bool) -> bool {
        if let Some((exists, at)) = self.checked.get(path)
            && now.saturating_duration_since(*at) < EXISTENCE_TTL
        {
            return *exists;
        }
        let exists = probe(path);
        self.checked.insert(path.to_path_buf(), (exists, now));
        exists
    }
}

/// Two paths designate the same file (case-insensitive on Windows).
fn same_path(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

/// Absolute, lexically cleaned form of `path`: a relative path is joined to `base`, `.`
/// components are dropped and `..` is resolved without touching the file system (the file may
/// not exist). `..` cannot climb above the root.
pub fn normalize(path: &Path, base: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    };
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => out.push(".."),
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Label of a row: the file name.
pub fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Folder of a row, shown in its tooltip.
pub fn folder_of(path: &Path) -> String {
    path.parent()
        .map_or_else(String::new, |p| p.display().to_string())
}

/// What the user asked for on a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowAction {
    /// Open the project (same path as File > Open).
    Open(PathBuf),
    /// Remove the project from the list, without opening it.
    Remove(PathBuf),
}

/// One row of a recent list: a button that opens the project (disabled if its file is missing,
/// with a tooltip saying so) and, at its end, a small red cross that removes it from the list.
/// The cross is only drawn while the row is hovered. Clicking the cross does not close the menu
/// (the caller closes it only after [`RowAction::Open`]).
///
/// `width` is the width available for the row.
pub fn row(ui: &mut egui::Ui, path: &Path, exists: bool, width: f32) -> Option<RowAction> {
    let mut action = None;
    let spacing = ui.spacing().item_spacing.x;
    ui.horizontal(|ui| {
        let label_width = (width - CROSS - spacing).max(CROSS);
        let button = egui::Button::new(name_of(path)).min_size(vec2(label_width, 0.0));
        let label = ui.add_enabled(exists, button);
        let label = if exists {
            label.on_hover_text(t!("recent.folder", folder = folder_of(path)))
        } else {
            label.on_disabled_hover_text(t!("recent.missing", path = path.display()))
        };
        if exists && label.clicked() {
            action = Some(RowAction::Open(path.to_path_buf()));
        }

        let (rect, cross) = ui.allocate_exact_size(vec2(CROSS, CROSS), Sense::click());
        let cross = cross.on_hover_text(t!("recent.remove.tooltip"));
        if label.hovered() || cross.hovered() {
            let c = rect.center();
            let r = CROSS * 0.3;
            let stroke = Stroke::new(1.6, theme::ERROR);
            let painter = ui.painter();
            painter.line_segment([c + vec2(-r, -r), c + vec2(r, r)], stroke);
            painter.line_segment([c + vec2(-r, r), c + vec2(r, -r)], stroke);
        }
        if cross.clicked() {
            action = Some(RowAction::Remove(path.to_path_buf()));
        }
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    fn names(r: &Recent) -> Vec<String> {
        r.entries()
            .iter()
            .map(|e| e.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn push_puts_the_newest_first() {
        let mut r = Recent::default();
        r.push(&p("/a/one.projekt"), Path::new("/"));
        r.push(&p("/a/two.projekt"), Path::new("/"));
        assert_eq!(names(&r), ["/a/two.projekt", "/a/one.projekt"]);
    }

    #[test]
    fn push_dedupes_by_moving_the_entry_to_the_front() {
        let mut r = Recent::default();
        r.push(&p("/a/one.projekt"), Path::new("/"));
        r.push(&p("/a/two.projekt"), Path::new("/"));
        r.push(&p("/a/one.projekt"), Path::new("/"));
        assert_eq!(names(&r), ["/a/one.projekt", "/a/two.projekt"]);
    }

    #[test]
    fn push_dedupes_equivalent_spellings() {
        let mut r = Recent::default();
        r.push(&p("/a/./b/../one.projekt"), Path::new("/"));
        r.push(&p("/a/one.projekt"), Path::new("/"));
        assert_eq!(names(&r), ["/a/one.projekt"]);
    }

    #[test]
    fn the_list_is_capped_and_drops_the_oldest() {
        let mut r = Recent::default();
        for i in 0..(CAPACITY + 3) {
            r.push(&p(&format!("/p/{i}.projekt")), Path::new("/"));
        }
        assert_eq!(r.entries().len(), CAPACITY);
        assert_eq!(r.entries()[0], p(&format!("/p/{}.projekt", CAPACITY + 2)));
        assert_eq!(r.entries()[CAPACITY - 1], p("/p/3.projekt"));
    }

    #[test]
    fn remove_takes_out_one_project_only() {
        let mut r = Recent::default();
        r.push(&p("/a/one.projekt"), Path::new("/"));
        r.push(&p("/a/two.projekt"), Path::new("/"));
        assert!(r.remove(&p("/a/one.projekt")));
        assert_eq!(names(&r), ["/a/two.projekt"]);
        assert!(!r.remove(&p("/a/one.projekt")), "already gone");
    }

    #[test]
    fn clear_empties_the_list() {
        let mut r = Recent::default();
        r.push(&p("/a/one.projekt"), Path::new("/"));
        r.clear();
        assert!(r.entries().is_empty());
    }

    #[test]
    fn text_round_trip_keeps_the_order() {
        let mut r = Recent::default();
        r.push(&p("/a/one.projekt"), Path::new("/"));
        r.push(&p("/b/two.projekt"), Path::new("/"));
        let back = Recent::from_text(&r.to_text());
        assert_eq!(back, r);
    }

    #[test]
    fn reading_skips_blanks_dedupes_and_caps() {
        let mut text = String::from("\n/a/one.projekt\r\n\n/a/one.projekt\n   \n");
        for i in 0..20 {
            text.push_str(&format!("/p/{i}.projekt\n"));
        }
        let r = Recent::from_text(&text);
        assert_eq!(r.entries().len(), CAPACITY);
        assert_eq!(r.entries()[0], p("/a/one.projekt"));
        assert_eq!(r.entries()[1], p("/p/0.projekt"));
    }

    #[test]
    fn paths_with_a_line_break_are_not_remembered() {
        let mut r = Recent::default();
        r.push(&p("/a/one\ntwo.projekt"), Path::new("/"));
        r.push(&p("/a/one\r.projekt"), Path::new("/"));
        assert!(r.entries().is_empty());
        assert!(Recent::from_text("/a/one\rtwo.projekt\n").entries().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn paths_that_are_not_utf8_are_not_remembered() {
        use std::os::unix::ffi::OsStrExt;
        let mut r = Recent::default();
        let bad = Path::new(std::ffi::OsStr::from_bytes(b"/a/\xff.projekt"));
        r.push(bad, Path::new("/"));
        assert!(r.entries().is_empty());
    }

    #[test]
    fn existence_is_checked_at_most_once_per_second() {
        let mut e = Existence::default();
        let t = Instant::now();
        let path = p("/a/one.projekt");
        assert!(e.cached(&path, t, |_| true));
        let soon = t + Duration::from_millis(900);
        assert!(e.cached(&path, soon, |_| panic!("still fresh")));
        assert!(!e.cached(&path, t + EXISTENCE_TTL, |_| false));
    }

    #[test]
    fn relative_paths_are_taken_from_the_base() {
        let mut r = Recent::default();
        r.push(&p("sub/../demo.projekt"), Path::new("/home/me/work"));
        assert_eq!(names(&r), ["/home/me/work/demo.projekt"]);
    }

    #[test]
    fn normalize_cleans_dots_and_parents() {
        let base = Path::new("/base");
        assert_eq!(
            normalize(&p("/x/./y/../z.projekt"), base),
            p("/x/z.projekt")
        );
        assert_eq!(
            normalize(&p("a/b/../c.projekt"), base),
            p("/base/a/c.projekt")
        );
        assert_eq!(
            normalize(&p("/../../x.projekt"), base),
            p("/x.projekt"),
            "no climbing above the root"
        );
        assert_eq!(normalize(&p("/x//y/"), base), p("/x/y"));
    }

    #[test]
    fn name_and_folder_of_a_project() {
        assert_eq!(name_of(&p("/a/b/soleil.projekt")), "soleil.projekt");
        assert_eq!(folder_of(&p("/a/b/soleil.projekt")), "/a/b");
    }
}
