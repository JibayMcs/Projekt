//! Help: keyboard shortcuts by theme, help window, examples to open and the empty state of the project.

use std::path::{Path, PathBuf};

use egui::{Align2, RichText, vec2};

use projekt_i18n::{t, translate};

use crate::theme;

/// Shortcut themes: (identifier, number of lines). The texts are in the catalog
/// (`help.shortcuts.<theme>.title`, `help.shortcuts.<theme>.<n>.keys` and `.role`).
const SHORTCUT_THEMES: &[(&str, usize)] = &[("file", 4), ("nodes", 8), ("navigation", 9), ("playback", 3), ("notes", 3), ("code", 4)];

/// Shortcuts by theme: (theme, [(keys, role)]). Single source of the help window.
pub fn shortcuts() -> Vec<(String, Vec<(String, String)>)> {
    SHORTCUT_THEMES
        .iter()
        .map(|(id, count)| {
            let lines = (0..*count)
                .map(|n| {
                    (
                        translate(&format!("help.shortcuts.{id}.{n}.keys"), &[]),
                        translate(&format!("help.shortcuts.{id}.{n}.role"), &[]),
                    )
                })
                .collect();
            (translate(&format!("help.shortcuts.{id}.title"), &[]), lines)
        })
        .collect()
}

/// Help window. Returns `false` when it should close.
pub fn window(ctx: &egui::Context) -> bool {
    let all = shortcuts();
    let shown = theme::Floating::new("help", t!("help.window.title")).width(theme::HELP_WIDTH).show(ctx, |ui| {
        // The keys column is as wide as the longest key, at most HELP_KEYS_WIDTH (a longer
        // gesture wraps): the descriptions get the rest, minus the room of the scroll bar.
        let mono = egui::TextStyle::Monospace.resolve(ui.style());
        let widest = ui.fonts_mut(|f| {
            all.iter()
                .flat_map(|(_, lines)| lines.iter())
                .map(|(key, _)| f.layout_no_wrap(key.clone(), mono.clone(), theme::TEXT).size().x)
                .fold(0.0, f32::max)
        });
        let keys_width = widest.ceil().min(theme::HELP_KEYS_WIDTH);
        let gap = theme::SPACE_XL;
        egui::ScrollArea::vertical().max_height(ui.available_height()).auto_shrink([false, true]).show(ui, |ui| {
            let text_width = (ui.available_width() - theme::SCROLL_GUTTER - keys_width - gap).max(keys_width);
            for (n, (theme_name, lines)) in all.iter().enumerate() {
                theme::window_section(ui, theme_name, n == 0);
                for (key, role) in lines {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        column(ui, keys_width, RichText::new(key).monospace().color(theme::TEXT_HEADER));
                        column(ui, text_width, RichText::new(role));
                    });
                }
            }
        });
    });
    !shown.closed
}

/// A wrapped text in a column of `width` points, top aligned.
fn column(ui: &mut egui::Ui, width: f32, text: RichText) {
    ui.allocate_ui_with_layout(vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(width);
        ui.add(egui::Label::new(text).wrap());
    });
}

/// Examples to offer: `.projekt` files of the `examples/v3` folder (`PROJEKT_EXAMPLES` variable,
/// current folder, executable folder or sources), sorted by name. At most `max`.
pub fn examples(max: usize) -> Vec<(String, PathBuf)> {
    let mut candidates: Vec<PathBuf> = vec![];
    if let Ok(d) = std::env::var("PROJEKT_EXAMPLES") {
        candidates.push(PathBuf::from(d));
    }
    candidates.push(PathBuf::from("examples/v3"));
    if let Ok(exe) = std::env::current_exe() {
        for a in exe.ancestors().skip(1).take(5) {
            candidates.push(a.join("examples/v3"));
        }
    }
    candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/v3"));
    for folder in candidates {
        let list = list_examples(&folder);
        if !list.is_empty() {
            return list.into_iter().take(max).collect();
        }
    }
    vec![]
}

fn list_examples(folder: &Path) -> Vec<(String, PathBuf)> {
    let Ok(it) = std::fs::read_dir(folder) else {
        return vec![];
    };
    let mut v: Vec<(String, PathBuf)> = it
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "projekt"))
        .filter_map(|p| {
            let stem = p.file_stem()?.to_string_lossy().into_owned();
            Some((name_readable(&stem), p))
        })
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

/// « pendules-ableton » devient « Pendules ableton ».
fn name_readable(stem: &str) -> String {
    let mut c = stem.replace(['-', '_'], " ").chars().collect::<Vec<_>>();
    if let Some(p) = c.first_mut() {
        *p = p.to_uppercase().next().unwrap_or(*p);
    }
    c.into_iter().collect()
}

/// Starting gestures shown in the empty state: (keys, role).
fn empty_gestures() -> Vec<(String, String)> {
    (0..6)
        .map(|n| {
            (
                translate(&format!("help.empty.gesture.{n}.keys"), &[]),
                translate(&format!("help.empty.gesture.{n}.role"), &[]),
            )
        })
        .collect()
}

/// Action chosen in the empty state.
pub enum ChoiceEmpty {
    Example(PathBuf),
    /// Opens a project of the recent list.
    Recent(PathBuf),
    /// Removes a project from the recent list.
    ForgetRecent(PathBuf),
    Library,
    Open,
    ImportComponent,
}

/// Empty state: a project without nodes. A centered panel with the starting gestures and examples.
pub fn state_empty(
    ctx: &egui::Context,
    area: egui::Rect,
    examples: &[(String, PathBuf)],
    recent: &[PathBuf],
    existence: &mut crate::recent::Existence,
) -> Option<ChoiceEmpty> {
    let mut choice = None;
    egui::Area::new(egui::Id::unique("projekt-empty-state"))
        .order(egui::Order::Middle)
        .pivot(Align2::CENTER_CENTER)
        .fixed_pos(area.center())
        .show(ctx, |ui| {
            theme::frame_window()
                .inner_margin(theme::margin(theme::SPACE_2XL))
                .show(ui, |ui| {
                    ui.set_width(theme::DIALOG_WIDTH);
                    ui.label(
                        RichText::new(t!("help.empty.title"))
                            .size(theme::TEXT_TITLE)
                            .color(theme::TEXT_HEADER),
                    );
                    ui.label(
                        RichText::new(t!("help.empty.subtitle"))
                            .color(theme::TEXT_SOFT),
                    );
                    ui.add_space(theme::SPACE_L);
                    egui::Grid::new("empty-state-gestures")
                        .num_columns(2)
                        .spacing([theme::SPACE_XL, theme::SPACE_S])
                        .show(ui, |ui| {
                            for (key, role) in empty_gestures() {
                                ui.label(RichText::new(key).monospace().color(theme::ACCENT));
                                ui.label(role);
                                ui.end_row();
                            }
                        });
                    ui.add_space(theme::SPACE_L);
                    ui.horizontal(|ui| {
                        if ui
                            .button(t!("help.empty.library.label"))
                            .on_hover_text(t!("help.empty.library.tooltip"))
                            .clicked()
                        {
                            choice = Some(ChoiceEmpty::Library);
                        }
                        if ui
                            .button(t!("help.empty.open.label"))
                            .on_hover_text(t!("help.empty.open.tooltip"))
                            .clicked()
                        {
                            choice = Some(ChoiceEmpty::Open);
                        }
                        if ui
                            .button(t!("help.empty.import_component.label"))
                            .on_hover_text(t!("help.empty.import_component.tooltip"))
                            .clicked()
                        {
                            choice = Some(ChoiceEmpty::ImportComponent);
                        }
                    });
                    if !recent.is_empty() {
                        theme::window_section(ui, &t!("recent.title"), false);
                        for path in recent {
                            let width = ui.available_width();
                            let exists = existence.is_file(path, std::time::Instant::now());
                            match crate::recent::row(ui, path, exists, width) {
                                Some(crate::recent::RowAction::Open(p)) => choice = Some(ChoiceEmpty::Recent(p)),
                                Some(crate::recent::RowAction::Remove(p)) => choice = Some(ChoiceEmpty::ForgetRecent(p)),
                                None => {}
                            }
                        }
                    }
                    if !examples.is_empty() {
                        theme::window_section(ui, &t!("help.empty.examples"), false);
                        ui.horizontal_wrapped(|ui| {
                            for (name, path) in examples {
                                if ui
                                    .button(name)
                                    .on_hover_text(t!("help.empty.example.tooltip", path = path.display()))
                                    .clicked()
                                {
                                    choice = Some(ChoiceEmpty::Example(path.clone()));
                                }
                            }
                        });
                    }
                });
        });
    choice
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_names_are_readable() {
        assert_eq!(name_readable("pendules-ableton"), "Pendules ableton");
        assert_eq!(name_readable("soleil"), "Soleil");
    }

    #[test]
    fn the_repository_examples_are_found() {
        let e = examples(50);
        assert!(e.iter().any(|(n, _)| n == "Demo"), "{e:?}");
        assert!(e.iter().all(|(_, p)| p.is_file()));
    }

    #[test]
    fn shortcuts_are_not_empty() {
        let all = shortcuts();
        assert!(all.iter().all(|(t, l)| !t.is_empty() && !l.is_empty()));
        assert!(all.iter().flat_map(|(_, l)| l.iter()).any(|(k, _)| k.contains("Ctrl+B")));
        assert!(projekt_i18n::missing().is_empty());
    }
}
