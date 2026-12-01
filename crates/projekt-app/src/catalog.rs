//! "Library" panel: all node types, sorted by category (same colors as the editor
//! headers), with search, description on hover and drag to the editor
//! (or double-click to add at the center of the view).

use std::collections::BTreeSet;

use egui::{Color32, RichText, Sense, vec2};
use projekt_graph::{NodeKindDef, component, registry};

use crate::theme;

/// Payload carried by a drag from the library: the node type identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DragNode(pub String);

/// What the user asked for in the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Double-click: add this type at the center of the editor.
    Add(String),
}

/// Panel state: search and collapsed categories.
#[derive(Default)]
pub struct Catalog {
    pub search: String,
    collapsed: BTreeSet<&'static str>,
    /// Request to focus the search field (Ctrl+B).
    pub focus_search: bool,
}

/// Readable description of a node type: hand-written text for known nodes, otherwise
/// derived from its ports.
pub fn description(def: &NodeKindDef) -> String {
    let known = match def.id.as_str() {
        "texture.noise" => {
            "Bruit procédural animé (Perlin, cellules...). Source d'images pour tout le reste."
        }
        "texture.color" => "Aplat d'une couleur unie.",
        "texture.gradient" => "Dégradé linéaire ou radial entre deux couleurs.",
        "texture.image" => {
            "Charge une image (PNG, JPEG, WebP). Déposez un fichier dans l'éditeur pour la créer."
        }
        "texture.video" => {
            "Lit une vidéo en boucle (décodage matériel si possible). Déposez un fichier pour la créer."
        }
        "texture.blur" => "Flou gaussien d'une texture.",
        "texture.mix" => "Mélange deux textures (fondu, addition, multiplication...).",
        "texture.composite" => "Superpose plusieurs textures avec un mode de fusion.",
        "texture.outlines" => "Détection de contours (filtre de Sobel).",
        "texture.threshold" => "Seuil noir et blanc à partir de la luminosité.",
        "texture.levels" => "Niveaux, contraste et gamma.",
        "texture.transform" => "Déplace, tourne et met à l'échelle une texture.",
        "texture.crop" => "Recadre une texture par proportions retirées de chaque bord.",
        "texture.displace" => "Déforme une texture avec une carte de déplacement.",
        "texture.chromatic_shift" => {
            "Sépare les canaux rouge, vert et bleu (aberration chromatique)."
        }
        "texture.color_map" => "Remappe la luminosité d'une texture sur une palette.",
        "texture.mask" => "Applique un masque (image ou luminosité) à une texture.",
        "texture.chroma_key" => "Incrustation sur fond coloré (fond vert).",
        "texture.luma_key" => {
            "Incrustation par la luminosité (noir ou blanc transparent)."
        }
        "texture.feedback" => "Réinjecte l'image précédente : traînées, échos, tunnels.",
        "texture.particles" => "Système de particules piloté par les canaux.",
        "texture.datamosh" => "Effet de compression cassée (datamoshing) sur une vidéo.",
        "texture.glsl" => "Fragment shader GLSL écrit dans le panneau de paramètres.",
        "texture.shader" => "Fragment shader WGSL écrit dans le panneau de paramètres.",
        "texture.lidar" => "Nuage de points 3D issu d'une image et d'une carte de profondeur.",
        "texture.relief3d" => "Relief 3D d'une texture vue d'une caméra orbitale.",
        "texture.render3d" => {
            "Dessine une scène 3D (géométries, lumières, caméra) dans une texture."
        }
        "channels.constant" => "Valeur constante, réglable et modulable.",
        "channels.noise" => "Bruit lissé : un canal qui varie doucement.",
        "channels.clock" => "Temps, battements et mesures calculés d'un tempo fixe.",
        "channels.smoothing" => "Lisse les variations d'un canal (attaque et relâche).",
        "channels.math" => "Opérations sur des canaux (somme, produit, min, max...).",
        "channels.trigger" => "Transforme un canal en impulsion au franchissement d'un seuil.",
        "channels.camera3d" => "Canaux d'une caméra orbitale (position, cible) pour le rendu 3D.",
        "value.lfo" => "Oscillateur basse fréquence : sinus, triangle, carré...",
        "audio.player" => {
            "Joue un fichier audio (mp3, wav, flac, ogg) et publie transport et analyse. Déposez un fichier pour le créer."
        }
        "audio.analysis" => {
            "Analyse le son d'une entrée audio (basses, médiums, aigus, niveau, attaques)."
        }
        "ableton.transport" => {
            "Transport d'Ableton Live reçu par Projekt Link : tempo, temps, mesures."
        }
        "ableton.macros" => "Les huit macros d'un rack Ableton.",
        "ableton.level" => "Niveau de sortie d'une piste Ableton.",
        "ableton.notes" => "Notes MIDI jouées sur une piste Ableton.",
        "ableton.presence" => "Présence d'un son sur une piste Ableton.",
        "geometry.cube" => "Cube : un maillage 3D de base.",
        "geometry.sphere" => "Sphère : un maillage 3D de base.",
        "geometry.plane" => "Plan : un maillage 3D de base.",
        "geometry.cylinder" => "Cylindre : un maillage 3D de base.",
        "geometry.torus" => "Tore : un maillage 3D de base.",
        "geometry.import_gltf" => {
            "Importe un modèle glTF ou GLB. Déposez un fichier dans l'éditeur pour le créer."
        }
        "geometry.transform" => "Déplace, tourne et met à l'échelle une géométrie 3D.",
        "geometry.merge" => "Réunit plusieurs géométries en une seule scène.",
        "geometry.instances" => "Répète une géométrie en grille, cercle ou aléatoire.",
        "geometry.material" => "Couleur, rugosité et métal d'une géométrie.",
        "geometry.light" => "Lumière (directionnelle, ponctuelle) pour le rendu 3D.",
        "output.screen" => "Fenêtre de sortie projecteur : plein écran, choix de l'écran.",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_string();
    }
    let ports = |v: &[projekt_graph::PortDef]| {
        v.iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    match (def.inputs.is_empty(), def.outputs.is_empty()) {
        (true, false) => format!("Source. Sorties : {}.", ports(&def.outputs)),
        (false, true) => format!("Entrées : {}.", ports(&def.inputs)),
        (false, false) => format!(
            "Entrées : {}. Sorties : {}.",
            ports(&def.inputs),
            ports(&def.outputs)
        ),
        (true, true) => def.label.clone(),
    }
}

/// Offered types, grouped by display category (order of `theme::CATEGORIES`), filtered by
/// the search (label, identifier, category and description). An empty category is omitted.
pub fn groups<'a>(
    search: &str,
    defs: impl Iterator<Item = &'a NodeKindDef>,
    in_component: bool,
) -> Vec<(&'static str, Vec<&'a NodeKindDef>)> {
    let defs: Vec<&NodeKindDef> = defs
        .filter(|k| in_component || !component::is_port_kind(&k.id))
        .collect();
    let q = search.trim();
    let found: Vec<&NodeKindDef> = if q.is_empty() {
        defs
    } else {
        let mut v = crate::search::search(q, defs.iter().copied());
        // The description counts too: "fichier", "vidéo", "particules".
        let folded = q.to_lowercase();
        for d in &defs {
            if !v.iter().any(|x| x.id == d.id) && description(d).to_lowercase().contains(&folded) {
                v.push(d);
            }
        }
        v
    };
    let mut groups: Vec<(&'static str, Vec<&NodeKindDef>)> = Vec::new();
    for category in theme::CATEGORIES {
        let mut v: Vec<&NodeKindDef> = found
            .iter()
            .copied()
            .filter(|k| theme::category(&k.id, &k.category) == category)
            .collect();
        if q.is_empty() {
            v.sort_by_key(|k| k.label.to_lowercase());
        }
        if !v.is_empty() {
            groups.push((category, v));
        }
    }
    groups
}

impl Catalog {
    /// Shows the panel. `in_component`: also offer the component inputs and outputs.
    pub fn show(&mut self, ui: &mut egui::Ui, in_component: bool) -> Option<Request> {
        let mut request = None;
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Rechercher un nœud…")
                .desired_width(f32::INFINITY),
        );
        field.clone().on_hover_text(
            "Cherche dans les noms, catégories et descriptions (Ctrl+B pour y revenir)",
        );
        if self.focus_search {
            self.focus_search = false;
            field.request_focus();
        }
        ui.add_space(2.0);
        ui.label(
            RichText::new("Glissez un nœud vers l'éditeur, ou double-cliquez")
                .small()
                .color(theme::TEXT_SOFT),
        );
        ui.add_space(4.0);
        let search = !self.search.trim().is_empty();
        let groups = groups(&self.search, registry().list(), in_component);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if groups.is_empty() {
                    ui.add_space(8.0);
                    ui.weak("Aucun nœud ne correspond.");
                }
                for (category, defs) in &groups {
                    let color = theme::color_category(category);
                    let open = search || !self.collapsed.contains(category);
                    // Category header: dot in the header color, name, count.
                    let (rect, rep) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
                    if rep.hovered() {
                        ui.painter()
                            .rect_filled(rect, 4.0, Color32::from_white_alpha(10));
                    }
                    let p = ui.painter();
                    p.rect_filled(
                        egui::Rect::from_min_size(
                            rect.left_center() + vec2(2.0, -7.0),
                            vec2(5.0, 14.0),
                        ),
                        2.0,
                        color,
                    );
                    // Drawn collapse arrow (no dependency on a symbol font).
                    let c = rect.left_center() + vec2(18.0, 0.0);
                    let arrow = if open {
                        vec![
                            c + vec2(-4.0, -2.5),
                            c + vec2(4.0, -2.5),
                            c + vec2(0.0, 3.0),
                        ]
                    } else {
                        vec![
                            c + vec2(-2.5, -4.0),
                            c + vec2(-2.5, 4.0),
                            c + vec2(3.0, 0.0),
                        ]
                    };
                    p.add(egui::Shape::convex_polygon(
                        arrow,
                        theme::TEXT_SOFT,
                        egui::Stroke::NONE,
                    ));
                    p.text(
                        rect.left_center() + vec2(30.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        category,
                        egui::FontId::proportional(13.5),
                        theme::TEXT,
                    );
                    p.text(
                        rect.right_center() - vec2(6.0, 0.0),
                        egui::Align2::RIGHT_CENTER,
                        defs.len().to_string(),
                        egui::FontId::proportional(12.0),
                        theme::TEXT_SOFT,
                    );
                    if rep
                        .on_hover_text(if open {
                            "Replier la catégorie"
                        } else {
                            "Déplier la catégorie"
                        })
                        .clicked()
                        && !search
                        && !self.collapsed.remove(category)
                    {
                        self.collapsed.insert(category);
                    }
                    if !open {
                        continue;
                    }
                    for def in defs {
                        if let Some(d) = line(ui, def, color) {
                            request = Some(d);
                        }
                    }
                    ui.add_space(4.0);
                }
            });
        request
    }
}

/// One library row: draggable, tooltip with the description and the ports.
fn line(ui: &mut egui::Ui, def: &NodeKindDef, color: Color32) -> Option<Request> {
    let (rect, rep) =
        ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click_and_drag());
    let p = ui.painter();
    if rep.hovered() || rep.dragged() {
        p.rect_filled(rect, 4.0, color.gamma_multiply(0.22));
    }
    p.circle_filled(rect.left_center() + vec2(14.0, 0.0), 3.5, color);
    p.text(
        rect.left_center() + vec2(26.0, 0.0),
        egui::Align2::LEFT_CENTER,
        &def.label,
        egui::FontId::proportional(13.5),
        theme::TEXT,
    );
    let mut request = None;
    if rep.drag_started() {
        egui::DragAndDrop::set_payload(ui.ctx(), DragNode(def.id.clone()));
    }
    if rep.double_clicked() {
        request = Some(Request::Add(def.id.clone()));
    }
    if rep.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        ghost(ui.ctx(), &def.label, color);
    } else {
        rep.on_hover_ui(|ui| {
            ui.set_max_width(300.0);
            ui.label(RichText::new(&def.label).strong());
            ui.label(
                RichText::new(&def.id)
                    .small()
                    .monospace()
                    .color(theme::TEXT_SOFT),
            );
            ui.add_space(2.0);
            ui.label(description(def));
            let ports = |v: &[projekt_graph::PortDef]| {
                v.iter()
                    .map(|p| format!("{} ({})", p.name, theme::name_type(p.type_)))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            if !def.inputs.is_empty() {
                ui.label(
                    RichText::new(format!("Entrées : {}", ports(&def.inputs)))
                        .small()
                        .color(theme::TEXT_SOFT),
                );
            }
            if !def.outputs.is_empty() {
                ui.label(
                    RichText::new(format!("Sorties : {}", ports(&def.outputs)))
                        .small()
                        .color(theme::TEXT_SOFT),
                );
            }
        });
    }
    request
}

/// Label following the pointer during a drag (preview of what will be created).
fn ghost(ctx: &egui::Context, label: &str, color: Color32) {
    let Some(pos) = ctx.pointer_latest_pos() else {
        return;
    };
    egui::Area::new(egui::Id::unique("projekt-fantome-noeud"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos + vec2(14.0, 10.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(color)
                .corner_radius(egui::CornerRadius::same(5))
                .inner_margin(egui::Margin::symmetric(10, 5))
                .shadow(egui::Shadow {
                    offset: [0, 3],
                    blur: 10,
                    spread: 0,
                    color: Color32::from_black_alpha(130),
                })
                .show(ui, |ui| {
                    ui.label(RichText::new(label).color(theme::TEXT_HEADER));
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_has_a_description_and_a_colored_category() {
        for def in registry().list() {
            assert!(!description(def).is_empty(), "{}", def.id);
            let c = theme::category(&def.id, &def.category);
            assert!(theme::CATEGORIES.contains(&c), "{} : {c}", def.id);
        }
    }

    #[test]
    fn groups_follow_the_category_order_and_omit_empty_ones() {
        let g = groups("", registry().list(), false);
        let names: Vec<&str> = g.iter().map(|(c, _)| *c).collect();
        let mut expected: Vec<&str> = theme::CATEGORIES.to_vec();
        expected.retain(|c| names.contains(c));
        assert_eq!(names, expected);
        assert!(names.contains(&"3D") && names.contains(&"Audio") && names.contains(&"Texture"));
        // Without an open component, the component ports are not offered.
        let all: Vec<&str> = g
            .iter()
            .flat_map(|(_, v)| v.iter().map(|k| k.id.as_str()))
            .collect();
        assert!(all.iter().all(|k| !component::is_port_kind(k)));
        assert!(all.contains(&"geometry.cube") && all.contains(&"audio.player"));
    }

    #[test]
    fn search_finds_by_name_and_by_description() {
        let by_name: Vec<&str> = groups("flou", registry().list(), false)
            .iter()
            .flat_map(|(_, v)| v.iter().map(|k| k.id.as_str()))
            .collect();
        assert!(by_name.contains(&"texture.blur"));
        let by_desc: Vec<&str> = groups("glTF", registry().list(), false)
            .iter()
            .flat_map(|(_, v)| v.iter().map(|k| k.id.as_str()))
            .collect();
        assert!(by_desc.contains(&"geometry.import_gltf"));
        assert!(groups("zzzzqqq", registry().list(), false).is_empty());
    }
}
