//! Aide : raccourcis clavier par thème, fenêtre d'aide, exemples à ouvrir et état vide du projet.

use std::path::{Path, PathBuf};

use egui::{Align2, RichText, vec2};

use crate::theme;

/// Raccourcis par thème : (thème, [(touches, rôle)]). Source unique de la fenêtre d'aide.
pub const RACCOURCIS: &[(&str, &[(&str, &str)])] = &[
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

/// Fenêtre d'aide. Renvoie `false` quand elle doit se fermer.
pub fn fenetre(ctx: &egui::Context) -> bool {
    let mut ouverte = true;
    let hauteur = (ctx.content_rect().height() - 140.0).clamp(200.0, 640.0);
    egui::Window::new("Raccourcis et aide")
        .open(&mut ouverte)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(hauteur)
                .min_scrolled_height(hauteur)
                .auto_shrink([true, false])
                .show(ui, |ui| {
                    // Une seule grille : les colonnes s'alignent d'une section à l'autre.
                    egui::Grid::new("raccourcis")
                        .num_columns(2)
                        .spacing([28.0, 5.0])
                        .show(ui, |ui| {
                            for (theme_nom, lignes) in RACCOURCIS {
                                ui.label(RichText::new(*theme_nom).strong().color(theme::ACCENT));
                                ui.label("");
                                ui.end_row();
                                for (touche, role) in *lignes {
                                    ui.label(
                                        RichText::new(*touche)
                                            .monospace()
                                            .color(theme::TEXTE_ENTETE),
                                    );
                                    ui.label(*role);
                                    ui.end_row();
                                }
                            }
                        });
                });
        });
    ouverte && !ctx.input(|i| i.key_pressed(egui::Key::Escape))
}

/// Exemples à proposer : fichiers `.projekt` du dossier `examples/v3` (variable `PROJEKT_EXEMPLES`,
/// dossier courant, dossier de l'exécutable ou sources), triés par nom. Au plus `max`.
pub fn exemples(max: usize) -> Vec<(String, PathBuf)> {
    let mut candidats: Vec<PathBuf> = vec![];
    if let Ok(d) = std::env::var("PROJEKT_EXEMPLES") {
        candidats.push(PathBuf::from(d));
    }
    candidats.push(PathBuf::from("examples/v3"));
    if let Ok(exe) = std::env::current_exe() {
        for a in exe.ancestors().skip(1).take(5) {
            candidats.push(a.join("examples/v3"));
        }
    }
    candidats.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/v3"));
    for dossier in candidats {
        let liste = lister_exemples(&dossier);
        if !liste.is_empty() {
            return liste.into_iter().take(max).collect();
        }
    }
    vec![]
}

fn lister_exemples(dossier: &Path) -> Vec<(String, PathBuf)> {
    let Ok(it) = std::fs::read_dir(dossier) else {
        return vec![];
    };
    let mut v: Vec<(String, PathBuf)> = it
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "projekt"))
        .filter_map(|p| {
            let stem = p.file_stem()?.to_string_lossy().into_owned();
            Some((nom_lisible(&stem), p))
        })
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

/// « pendules-ableton » devient « Pendules ableton ».
fn nom_lisible(stem: &str) -> String {
    let mut c = stem.replace(['-', '_'], " ").chars().collect::<Vec<_>>();
    if let Some(p) = c.first_mut() {
        *p = p.to_uppercase().next().unwrap_or(*p);
    }
    c.into_iter().collect()
}

/// Action choisie dans l'état vide.
pub enum ChoixVide {
    Exemple(PathBuf),
    Bibliotheque,
    Ouvrir,
    ImporterComposant,
}

/// État vide : projet sans nœud. Un panneau centré avec les gestes de départ et des exemples.
pub fn etat_vide(
    ctx: &egui::Context,
    zone: egui::Rect,
    exemples: &[(String, PathBuf)],
) -> Option<ChoixVide> {
    let mut choix = None;
    egui::Area::new(egui::Id::unique("projekt-etat-vide"))
        .order(egui::Order::Middle)
        .fixed_pos(zone.center() - vec2(230.0, 170.0))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::FOND_PANNEAU.gamma_multiply(0.92))
                .stroke(egui::Stroke::new(1.0, theme::BORD))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::same(22))
                .show(ui, |ui| {
                    ui.set_width(416.0);
                    ui.label(
                        RichText::new("Projet vide")
                            .size(22.0)
                            .color(theme::TEXTE_ENTETE),
                    );
                    ui.label(
                        RichText::new("Commencez par un nœud, un fichier ou un exemple.")
                            .color(theme::TEXTE_DOUX),
                    );
                    ui.add_space(12.0);
                    egui::Grid::new("etat-vide-gestes")
                        .num_columns(2)
                        .spacing([16.0, 7.0])
                        .show(ui, |ui| {
                            for (touche, role) in [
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
                                ui.label(RichText::new(touche).monospace().color(theme::ACCENT));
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
                            choix = Some(ChoixVide::Bibliotheque);
                        }
                        if ui
                            .button("Ouvrir un projet…")
                            .on_hover_text("Ctrl+O")
                            .clicked()
                        {
                            choix = Some(ChoixVide::Ouvrir);
                        }
                        if ui
                            .button("Importer un composant…")
                            .on_hover_text("Fichier .projekt-comp")
                            .clicked()
                        {
                            choix = Some(ChoixVide::ImporterComposant);
                        }
                    });
                    if !exemples.is_empty() {
                        ui.add_space(14.0);
                        ui.label(RichText::new("Exemples").strong());
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            for (nom, chemin) in exemples {
                                if ui
                                    .button(nom)
                                    .on_hover_text(format!("Ouvre {}", chemin.display()))
                                    .clicked()
                                {
                                    choix = Some(ChoixVide::Exemple(chemin.clone()));
                                }
                            }
                        });
                    }
                });
        });
    choix
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_noms_d_exemples_sont_lisibles() {
        assert_eq!(nom_lisible("pendules-ableton"), "Pendules ableton");
        assert_eq!(nom_lisible("soleil"), "Soleil");
    }

    #[test]
    fn les_exemples_du_depot_sont_trouves() {
        let e = exemples(50);
        assert!(e.iter().any(|(n, _)| n == "Soleil"), "{e:?}");
        assert!(e.iter().all(|(_, p)| p.is_file()));
    }

    #[test]
    fn les_raccourcis_ne_sont_pas_vides() {
        assert!(
            RACCOURCIS
                .iter()
                .all(|(t, l)| !t.is_empty() && !l.is_empty())
        );
        assert!(
            RACCOURCIS
                .iter()
                .flat_map(|(_, l)| l.iter())
                .any(|(k, _)| k.contains("Ctrl+B"))
        );
    }
}
