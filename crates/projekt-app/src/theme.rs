//! Thème de Projekt : la palette et les réglages visuels sont définis ICI, et nulle part ailleurs.
//! Sombre, sobre, avec des accents par catégorie de nœud et par type de port, dans l'esprit des
//! éditeurs de nœuds (lisibilité d'abord) sans en copier l'identité.

use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Visuals};
use projekt_graph::PortType;

// --- Surfaces -----------------------------------------------------------------------------------

/// Fond de l'éditeur de nœuds.
pub const FOND_EDITEUR: Color32 = Color32::from_rgb(19, 20, 24);
/// Lignes de la grille (très discrètes).
pub const GRILLE: Color32 = Color32::from_rgb(29, 31, 37);
/// Fond des panneaux (paramètres, barre d'état, menus).
pub const FOND_PANNEAU: Color32 = Color32::from_rgb(26, 28, 33);
/// Fond des zones en retrait (champs, aperçus, courbes).
pub const FOND_CREUX: Color32 = Color32::from_rgb(15, 16, 19);
/// Fond d'un nœud.
pub const FOND_NOEUD: Color32 = Color32::from_rgb(37, 39, 46);
/// Contour d'un nœud au repos.
pub const BORD_NOEUD: Color32 = Color32::from_rgb(60, 63, 73);
/// Contour des cadres et séparateurs.
pub const BORD: Color32 = Color32::from_rgb(48, 51, 59);

// --- Texte --------------------------------------------------------------------------------------

pub const TEXTE: Color32 = Color32::from_rgb(222, 225, 232);
pub const TEXTE_DOUX: Color32 = Color32::from_rgb(145, 150, 162);
/// Texte sur un en-tête coloré.
pub const TEXTE_ENTETE: Color32 = Color32::from_rgb(246, 247, 250);

// --- États --------------------------------------------------------------------------------------

/// Sélection et survol.
pub const ACCENT: Color32 = Color32::from_rgb(96, 156, 245);
pub const ERREUR: Color32 = Color32::from_rgb(232, 76, 76);
pub const ERREUR_FOND: Color32 = Color32::from_rgb(58, 27, 29);
pub const ERREUR_TEXTE: Color32 = Color32::from_rgb(255, 150, 150);
pub const AVERTISSEMENT: Color32 = Color32::from_rgb(240, 192, 84);
pub const OK: Color32 = Color32::from_rgb(110, 214, 140);
/// Paramètre lié à un canal (modulation) : la couleur des ports Canaux.
pub const MODULATION: Color32 = Color32::from_rgb(86, 204, 124);

// --- Catégories de nœuds ------------------------------------------------------------------------

/// Catégories affichées, dans l'ordre de la légende.
pub const CATEGORIES: [&str; 7] = ["Texture", "Canaux", "Ableton", "Audio", "3D", "Composant", "Sortie"];

/// Catégorie d'affichage d'un type de nœud (`kind` : identifiant du registre, `categorie` : celle
/// du registre). Les nœuds 3D et audio sont isolés de leur catégorie d'origine.
pub fn categorie(kind: &str, categorie: &str) -> &'static str {
    if kind == projekt_graph::component::KIND_COMPONENT {
        "Composant"
    } else if kind == "output.screen" || categorie == "Sortie" {
        "Sortie"
    } else if kind.contains("3d") || kind.contains("lidar") || kind.starts_with("geometry.") {
        "3D"
    } else if kind.starts_with("audio.") {
        "Audio"
    } else if kind.starts_with("ableton.") || categorie == "Ableton" {
        "Ableton"
    } else if categorie == "Canaux" || categorie == "Valeur" {
        "Canaux"
    } else {
        "Texture"
    }
}

/// Couleur d'en-tête d'une catégorie (saturation moyenne : le texte blanc reste lisible).
pub fn couleur_categorie(categorie: &str) -> Color32 {
    match categorie {
        "Canaux" => Color32::from_rgb(40, 138, 84),
        "Ableton" => Color32::from_rgb(196, 66, 118),
        "Audio" => Color32::from_rgb(34, 140, 150),
        "3D" => Color32::from_rgb(112, 92, 204),
        "Composant" => Color32::from_rgb(86, 98, 122),
        "Sortie" => Color32::from_rgb(190, 60, 60),
        // Texture et inconnu.
        _ => Color32::from_rgb(196, 112, 36),
    }
}

/// Titre de section d'un panneau : petites capitales discrètes, filet dessous.
pub fn titre_section(ui: &mut egui::Ui, texte: &str) {
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(texte.to_uppercase())
            .size(11.5)
            .strong()
            .color(TEXTE_DOUX),
    );
    ui.add_space(1.0);
}

/// Taille d'une icône : celle du texte courant (suit le zoom de l'éditeur).
fn taille_icone(ui: &egui::Ui) -> f32 {
    ui.text_style_height(&TextStyle::Body) * 0.85
}

/// Icône de composant : un carré creux contenant un carré plein (dessinée, aucune police requise).
pub fn icone_composant(ui: &mut egui::Ui, couleur: Color32) {
    let t = taille_icone(ui);
    let (r, _) = ui.allocate_exact_size(egui::vec2(t, t), egui::Sense::hover());
    let p = ui.painter();
    let e = (t / 11.0).max(1.0);
    p.rect_stroke(r.shrink(e * 0.5), t * 0.2, Stroke::new(e * 1.3, couleur), egui::StrokeKind::Inside);
    p.rect_filled(r.shrink(t * 0.3), t * 0.08, couleur);
}

/// Icône de modulation : une petite onde (dessinée), la couleur des canaux.
pub fn icone_modulation(ui: &mut egui::Ui, couleur: Color32) {
    let t = taille_icone(ui);
    let (r, _) = ui.allocate_exact_size(egui::vec2(t * 1.3, t), egui::Sense::hover());
    let points: Vec<egui::Pos2> = (0..=16)
        .map(|i| {
            let x = i as f32 / 16.0;
            egui::pos2(r.left() + x * r.width(), r.center().y - (x * std::f32::consts::TAU).sin() * r.height() * 0.32)
        })
        .collect();
    ui.painter().add(egui::Shape::line(points, Stroke::new((t / 7.0).max(1.2), couleur)));
}

// --- Types de ports -----------------------------------------------------------------------------

pub fn couleur_port(t: PortType) -> Color32 {
    match t {
        PortType::Texture => Color32::from_rgb(240, 156, 56),
        PortType::Channels => Color32::from_rgb(92, 206, 128),
        PortType::Geometry => Color32::from_rgb(98, 160, 248),
        PortType::Value => Color32::from_rgb(196, 198, 208),
    }
}

pub fn nom_type(t: PortType) -> &'static str {
    match t {
        PortType::Texture => "Texture",
        PortType::Channels => "Canaux",
        PortType::Geometry => "Géométrie",
        PortType::Value => "Valeur",
    }
}

// --- Formatage ----------------------------------------------------------------------------------

/// Valeur numérique courte et stable (mini courbes, pastilles) : au plus 5 caractères utiles.
pub fn format_valeur(v: f32) -> String {
    if !v.is_finite() {
        return "-".into();
    }
    let a = v.abs();
    if a >= 10_000.0 {
        format!("{:.0}k", v / 1000.0)
    } else if a >= 1000.0 {
        format!("{:.1}k", v / 1000.0)
    } else if a >= 100.0 {
        format!("{v:.0}")
    } else if a >= 10.0 {
        format!("{v:.1}")
    } else if a < 0.0005 {
        "0".into()
    } else {
        format!("{v:.2}")
    }
}

/// Texte tronqué à `max` caractères (avec une ellipse), pour les noms de canaux.
pub fn tronquer(texte: &str, max: usize) -> String {
    if texte.chars().count() <= max {
        texte.to_string()
    } else {
        let mut s: String = texte.chars().take(max.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

// --- Application au contexte egui ---------------------------------------------------------------

/// Applique le thème : visuels, tailles de police minimales lisibles, espacements.
pub fn appliquer(ctx: &egui::Context) {
    ctx.set_visuals(visuels());
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, FontId::new(12.5, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(13.5, FontFamily::Proportional)),
            (TextStyle::Heading, FontId::new(17.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(9.0, 3.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.indent = 16.0;
        s.spacing.menu_spacing = 2.0;
        s.interaction.tooltip_delay = 0.35;
        s.spacing.slider_width = 160.0;
        s.spacing.slider_rail_height = 6.0;
        s.spacing.combo_width = 140.0;
        s.spacing.menu_margin = Margin::same(8);
        s.spacing.window_margin = Margin::same(10);
    });
}

fn visuels() -> Visuals {
    let mut v = Visuals::dark();
    v.override_text_color = None;
    v.panel_fill = FOND_PANNEAU;
    v.window_fill = FOND_PANNEAU;
    v.extreme_bg_color = FOND_CREUX;
    v.faint_bg_color = Color32::from_rgb(31, 33, 39);
    v.code_bg_color = FOND_CREUX;
    v.window_stroke = Stroke::new(1.0, BORD);
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    v.window_shadow = Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(110) };
    v.popup_shadow = Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(100) };
    v.hyperlink_color = ACCENT;
    v.warn_fg_color = AVERTISSEMENT;
    v.error_fg_color = ERREUR_TEXTE;
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(96, 156, 245, 70);
    v.selection.stroke = Stroke::new(1.0, ACCENT);

    let rayon = CornerRadius::same(5);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = FOND_PANNEAU;
    w.noninteractive.weak_bg_fill = FOND_PANNEAU;
    w.noninteractive.bg_stroke = Stroke::new(1.0, BORD);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXTE);
    w.noninteractive.corner_radius = rayon;
    w.inactive.bg_fill = Color32::from_rgb(46, 49, 58);
    w.inactive.weak_bg_fill = Color32::from_rgb(42, 45, 53);
    w.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(58, 62, 72));
    w.inactive.fg_stroke = Stroke::new(1.0, TEXTE);
    w.inactive.corner_radius = rayon;
    w.hovered.bg_fill = Color32::from_rgb(58, 63, 76);
    w.hovered.weak_bg_fill = Color32::from_rgb(52, 57, 69);
    w.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    w.hovered.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    w.hovered.corner_radius = rayon;
    w.active.bg_fill = Color32::from_rgb(66, 94, 150);
    w.active.weak_bg_fill = Color32::from_rgb(60, 84, 134);
    w.active.bg_stroke = Stroke::new(1.0, ACCENT);
    w.active.fg_stroke = Stroke::new(2.0, Color32::WHITE);
    w.active.corner_radius = rayon;
    w.open.bg_fill = Color32::from_rgb(46, 49, 58);
    w.open.weak_bg_fill = Color32::from_rgb(46, 49, 58);
    w.open.corner_radius = rayon;
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_valeurs_sont_courtes_et_stables() {
        assert_eq!(format_valeur(0.0), "0");
        assert_eq!(format_valeur(0.256), "0.26");
        assert_eq!(format_valeur(-3.14159), "-3.14");
        assert_eq!(format_valeur(12.345), "12.3");
        assert_eq!(format_valeur(440.4), "440");
        assert_eq!(format_valeur(2500.0), "2.5k");
        assert_eq!(format_valeur(44100.0), "44k");
        assert_eq!(format_valeur(f32::NAN), "-");
        assert!(format_valeur(-12345.678).chars().count() <= 5);
    }

    #[test]
    fn les_categories_sont_distinguees() {
        assert_eq!(categorie("texture.noise", "Texture"), "Texture");
        assert_eq!(categorie("channels.camera3d", "Canaux"), "3D");
        assert_eq!(categorie("texture.relief3d", "Texture"), "3D");
        assert_eq!(categorie("geometry.sphere", "Geometrie"), "3D");
        assert_eq!(categorie("audio.analysis", "Canaux"), "Audio");
        assert_eq!(categorie("ableton.notes", "Ableton"), "Ableton");
        assert_eq!(categorie("component", "Composant"), "Composant");
        assert_eq!(categorie("output.screen", "Sortie"), "Sortie");
        // Chaque catégorie a sa couleur propre.
        let mut couleurs: Vec<_> = CATEGORIES.iter().map(|c| couleur_categorie(c)).collect();
        couleurs.sort_by_key(|c| c.to_array());
        couleurs.dedup();
        assert_eq!(couleurs.len(), CATEGORIES.len());
    }

    #[test]
    fn un_nom_trop_long_est_tronque_avec_une_ellipse() {
        assert_eq!(tronquer("abc", 5), "abc");
        assert_eq!(tronquer("abcdefgh", 5), "abcd…");
    }
}
