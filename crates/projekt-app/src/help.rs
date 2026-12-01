//! Help: keyboard shortcuts by theme, help window, examples to open and the empty state of the project.

use std::path::{Path, PathBuf};

use egui::{Align2, RichText, vec2};

use crate::theme;

/// Shortcuts by theme: (theme, [(keys, role)]). Single source of the help window.
pub const SHORTCUTS: &[(&str, &[(&str, &str)])] = &[
    (
        "Fichier",
        &[
            ("Ctrl+N / Ctrl+O / Ctrl+S", "Nouveau, ouvrir, enregistrer"),
            ("Ctrl+Maj+S", "Enregistrer sous"),
            ("Ctrl+Z / Ctrl+Maj+Z", "Annuler / rétablir"),
            (
                "Déposer un fichier",
                "Vidéo, image, audio, glTF, .projekt-comp : crée le nœud",
            ),
        ],
    ),
    (
        "Nœuds",
        &[
            (
                "Tab",
                "Rechercher et ajouter un nœud sous la souris (flèches, Entrée)",
            ),
            ("Ctrl+B", "Ouvrir la bibliothèque de nœuds et chercher"),
            ("Clic droit", "Menu du fond, d'un nœud ou d'un fil"),
            (
                "Ctrl+C / Ctrl+X / Ctrl+V",
                "Copier, couper, coller à la position de la souris",
            ),
            ("Ctrl+D", "Dupliquer la sélection"),
            ("Suppr", "Supprimer la sélection"),
            ("Ctrl+G / Ctrl+Maj+G", "Grouper en composant / dégrouper"),
            (
                "Ctrl+R",
                "Ranger la sélection (ou le niveau) de gauche à droite",
            ),
        ],
    ),
    (
        "Navigation",
        &[
            ("Clic, Maj+clic", "Sélectionner, ajouter à la sélection"),
            ("Maj+glisser", "Sélection par rectangle"),
            ("Ctrl+A", "Tout sélectionner"),
            ("Molette, Ctrl+molette", "Défiler, zoomer"),
            ("F / Accueil", "Cadrer la sélection / tout cadrer"),
            ("Double-clic sur un composant", "Entrer dans le composant"),
            (
                "Échap, Retour arrière",
                "Fermer une fenêtre, sortir du composant ouvert",
            ),
            ("Ctrl+E", "Afficher l'arborescence du projet"),
        ],
    ),
    (
        "Lecture et sortie",
        &[
            (
                "Espace",
                "Lecture / pause du temps du projet (la sortie reste affichée)",
            ),
            ("F11", "Plein écran des sorties"),
            ("F1 ou ?", "Cette fenêtre d'aide"),
        ],
    ),
    (
        "Notes et cadres",
        &[
            ("Double-clic sur un cadre ou une note", "Modifier"),
            ("Poignée en bas à droite", "Redimensionner"),
            (
                "Glisser un cadre",
                "Déplace le cadre et les nœuds qu'il regroupe",
            ),
        ],
    ),
];

/// Help window. Returns `false` when it should close.
pub fn window(ctx: &egui::Context) -> bool {
    let mut open = true;
    let height = (ctx.content_rect().height() - 140.0).clamp(200.0, 640.0);
    egui::Window::new("Raccourcis et aide")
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
                    egui::Grid::new("raccourcis")
                        .num_columns(2)
                        .spacing([28.0, 5.0])
                        .show(ui, |ui| {
                            for (theme_name, lines) in SHORTCUTS {
                                ui.label(RichText::new(*theme_name).strong().color(theme::ACCENT));
                                ui.label("");
                                ui.end_row();
                                for (key, role) in *lines {
                                    ui.label(
                                        RichText::new(*key)
                                            .monospace()
                                            .color(theme::TEXT_HEADER),
                                    );
                                    ui.label(*role);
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

/// Action chosen in the empty state.
pub enum ChoiceEmpty {
    Example(PathBuf),
    Library,
    Open,
    ImportComponent,
}

/// Empty state: a project without nodes. A centered panel with the starting gestures and examples.
pub fn state_empty(
    ctx: &egui::Context,
    area: egui::Rect,
    examples: &[(String, PathBuf)],
) -> Option<ChoiceEmpty> {
    let mut choice = None;
    egui::Area::new(egui::Id::unique("projekt-etat-vide"))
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
                        RichText::new("Projet vide")
                            .size(22.0)
                            .color(theme::TEXT_HEADER),
                    );
                    ui.label(
                        RichText::new("Commencez par un nœud, un fichier ou un exemple.")
                            .color(theme::TEXT_SOFT),
                    );
                    ui.add_space(12.0);
                    egui::Grid::new("etat-vide-gestes")
                        .num_columns(2)
                        .spacing([16.0, 7.0])
                        .show(ui, |ui| {
                            for (key, role) in [
                                ("Tab", "Ajouter un nœud sous la souris"),
                                ("Clic droit", "Menu d'ajout, notes et cadres"),
                                (
                                    "Glisser un fichier",
                                    "Vidéo, image, audio, glTF : crée le nœud",
                                ),
                                ("Ctrl+B", "Bibliothèque de nœuds"),
                                ("Espace", "Lecture / pause du temps"),
                                ("F1", "Tous les raccourcis"),
                            ] {
                                ui.label(RichText::new(key).monospace().color(theme::ACCENT));
                                ui.label(role);
                                ui.end_row();
                            }
                        });
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui
                            .button("Bibliothèque")
                            .on_hover_text("Ouvre le panneau des nœuds (Ctrl+B)")
                            .clicked()
                        {
                            choice = Some(ChoiceEmpty::Library);
                        }
                        if ui
                            .button("Ouvrir un projet…")
                            .on_hover_text("Ctrl+O")
                            .clicked()
                        {
                            choice = Some(ChoiceEmpty::Open);
                        }
                        if ui
                            .button("Importer un composant…")
                            .on_hover_text("Fichier .projekt-comp")
                            .clicked()
                        {
                            choice = Some(ChoiceEmpty::ImportComponent);
                        }
                    });
                    if !examples.is_empty() {
                        ui.add_space(14.0);
                        ui.label(RichText::new("Exemples").strong());
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            for (name, path) in examples {
                                if ui
                                    .button(name)
                                    .on_hover_text(format!("Ouvre {}", path.display()))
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
        assert!(
            SHORTCUTS
                .iter()
                .all(|(t, l)| !t.is_empty() && !l.is_empty())
        );
        assert!(
            SHORTCUTS
                .iter()
                .flat_map(|(_, l)| l.iter())
                .any(|(k, _)| k.contains("Ctrl+B"))
        );
    }
}
