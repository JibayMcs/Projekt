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
    let mut open = true;
    let height = (ctx.content_rect().height() - 140.0).clamp(200.0, 640.0);
    egui::Window::new(t!("help.window.title"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(height)
                .min_scrolled_height(height)
                .auto_shrink([true, false])
                .show(ui, |ui| {
                    // A single grid: the columns line up from one section to the next.
                    egui::Grid::new("shortcuts")
                        .num_columns(2)
                        .spacing([28.0, 5.0])
                        .show(ui, |ui| {
                            for (theme_name, lines) in shortcuts() {
                                ui.label(RichText::new(theme_name).strong().color(theme::ACCENT));
                                ui.label("");
                                ui.end_row();
                                for (key, role) in lines {
                                    ui.label(
                                        RichText::new(key)
                                            .monospace()
                                            .color(theme::TEXT_HEADER),
                                    );
                                    ui.label(role);
                                    ui.end_row();
                                }
                            }
                        });
                });
        });
    open && !ctx.input(|i| i.key_pressed(egui::Key::Escape))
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
        .fixed_pos(area.center() - vec2(230.0, 170.0))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::BACKGROUND_PANEL.gamma_multiply(0.92))
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::same(22))
                .show(ui, |ui| {
                    ui.set_width(416.0);
                    ui.label(
                        RichText::new(t!("help.empty.title"))
                            .size(22.0)
                            .color(theme::TEXT_HEADER),
                    );
                    ui.label(
                        RichText::new(t!("help.empty.subtitle"))
                            .color(theme::TEXT_SOFT),
                    );
                    ui.add_space(12.0);
                    egui::Grid::new("empty-state-gestures")
                        .num_columns(2)
                        .spacing([16.0, 7.0])
                        .show(ui, |ui| {
                            for (key, role) in empty_gestures() {
                                ui.label(RichText::new(key).monospace().color(theme::ACCENT));
                                ui.label(role);
                                ui.end_row();
                            }
                        });
                    ui.add_space(12.0);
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
                        ui.add_space(14.0);
                        ui.label(RichText::new(t!("recent.title")).strong());
                        ui.add_space(2.0);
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
                        ui.add_space(14.0);
                        ui.label(RichText::new(t!("help.empty.examples")).strong());
                        ui.add_space(2.0);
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
        assert!(e.iter().any(|(n, _)| n == "Soleil"), "{e:?}");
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
