//! Panneau « Bibliothèque » : tous les types de nœuds, rangés par catégorie (mêmes couleurs que
//! les en-têtes de l'éditeur), avec recherche, description au survol et glisser vers l'éditeur
//! (ou double-clic pour ajouter au centre de la vue).

use std::collections::BTreeSet;

use egui::{Color32, RichText, Sense, vec2};
use projekt_graph::{NodeKindDef, composant, registry};

use crate::recherche::rechercher;
use crate::theme;

/// Charge transportée par un glisser depuis la bibliothèque : l'identifiant du type de nœud.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlisserNoeud(pub String);

/// Ce que l'utilisateur a demandé dans le panneau.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Demande {
    /// Double-clic : ajouter ce type au centre de l'éditeur.
    Ajouter(String),
}

/// État du panneau : recherche et catégories repliées.
#[derive(Default)]
pub struct Catalogue {
    pub recherche: String,
    repliees: BTreeSet<&'static str>,
    /// Demande de focus sur le champ de recherche (Ctrl+B).
    pub focus_recherche: bool,
}

/// Description lisible d'un type de nœud : texte écrit à la main pour les nœuds connus, sinon
/// déduite de ses ports.
pub fn description(def: &NodeKindDef) -> String {
    let connue = match def.id.as_str() {
        "texture.bruit" => {
            "Bruit procédural animé (Perlin, cellules...). Source d'images pour tout le reste."
        }
        "texture.couleur" => "Aplat d'une couleur unie.",
        "texture.degrade" => "Dégradé linéaire ou radial entre deux couleurs.",
        "texture.image" => {
            "Charge une image (PNG, JPEG, WebP). Déposez un fichier dans l'éditeur pour la créer."
        }
        "texture.video" => {
            "Lit une vidéo en boucle (décodage matériel si possible). Déposez un fichier pour la créer."
        }
        "texture.flou" => "Flou gaussien d'une texture.",
        "texture.mix" => "Mélange deux textures (fondu, addition, multiplication...).",
        "texture.composite" => "Superpose plusieurs textures avec un mode de fusion.",
        "texture.contours" => "Détection de contours (filtre de Sobel).",
        "texture.seuil" => "Seuil noir et blanc à partir de la luminosité.",
        "texture.niveaux" => "Niveaux, contraste et gamma.",
        "texture.transformation" => "Déplace, tourne et met à l'échelle une texture.",
        "texture.recadrage" => "Recadre une texture par proportions retirées de chaque bord.",
        "texture.deplacement" => "Déforme une texture avec une carte de déplacement.",
        "texture.decalage_chromatique" => {
            "Sépare les canaux rouge, vert et bleu (aberration chromatique)."
        }
        "texture.carte_couleurs" => "Remappe la luminosité d'une texture sur une palette.",
        "texture.masque" => "Applique un masque (image ou luminosité) à une texture.",
        "texture.incrustation_couleur" => "Incrustation sur fond coloré (fond vert).",
        "texture.incrustation_luminance" => {
            "Incrustation par la luminosité (noir ou blanc transparent)."
        }
        "texture.retroaction" => "Réinjecte l'image précédente : traînées, échos, tunnels.",
        "texture.particules" => "Système de particules piloté par les canaux.",
        "texture.datamosh" => "Effet de compression cassée (datamoshing) sur une vidéo.",
        "texture.glsl" => "Fragment shader GLSL écrit dans le panneau de paramètres.",
        "texture.shader" => "Fragment shader WGSL écrit dans le panneau de paramètres.",
        "texture.lidar" => "Nuage de points 3D issu d'une image et d'une carte de profondeur.",
        "texture.relief3d" => "Relief 3D d'une texture vue d'une caméra orbitale.",
        "texture.rendu3d" => {
            "Dessine une scène 3D (géométries, lumières, caméra) dans une texture."
        }
        "canaux.constante" => "Valeur constante, réglable et modulable.",
        "canaux.bruit" => "Bruit lissé : un canal qui varie doucement.",
        "canaux.horloge" => "Temps, battements et mesures calculés d'un tempo fixe.",
        "canaux.lissage" => "Lisse les variations d'un canal (attaque et relâche).",
        "canaux.maths" => "Opérations sur des canaux (somme, produit, min, max...).",
        "canaux.declencheur" => "Transforme un canal en impulsion au franchissement d'un seuil.",
        "canaux.camera3d" => "Canaux d'une caméra orbitale (position, cible) pour le rendu 3D.",
        "valeur.lfo" => "Oscillateur basse fréquence : sinus, triangle, carré...",
        "audio.lecteur" => {
            "Joue un fichier audio (mp3, wav, flac, ogg) et publie transport et analyse. Déposez un fichier pour le créer."
        }
        "audio.analyse" => {
            "Analyse le son d'une entrée audio (basses, médiums, aigus, niveau, attaques)."
        }
        "ableton.transport" => {
            "Transport d'Ableton Live reçu par Projekt Link : tempo, temps, mesures."
        }
        "ableton.macros" => "Les huit macros d'un rack Ableton.",
        "ableton.niveau" => "Niveau de sortie d'une piste Ableton.",
        "ableton.notes" => "Notes MIDI jouées sur une piste Ableton.",
        "ableton.presence" => "Présence d'un son sur une piste Ableton.",
        "geometrie.cube" => "Cube : un maillage 3D de base.",
        "geometrie.sphere" => "Sphère : un maillage 3D de base.",
        "geometrie.plan" => "Plan : un maillage 3D de base.",
        "geometrie.cylindre" => "Cylindre : un maillage 3D de base.",
        "geometrie.tore" => "Tore : un maillage 3D de base.",
        "geometrie.import_gltf" => {
            "Importe un modèle glTF ou GLB. Déposez un fichier dans l'éditeur pour le créer."
        }
        "geometrie.transformation" => "Déplace, tourne et met à l'échelle une géométrie 3D.",
        "geometrie.fusion" => "Réunit plusieurs géométries en une seule scène.",
        "geometrie.instances" => "Répète une géométrie en grille, cercle ou aléatoire.",
        "geometrie.materiau" => "Couleur, rugosité et métal d'une géométrie.",
        "geometrie.lumiere" => "Lumière (directionnelle, ponctuelle) pour le rendu 3D.",
        "sortie.ecran" => "Fenêtre de sortie projecteur : plein écran, choix de l'écran.",
        _ => "",
    };
    if !connue.is_empty() {
        return connue.to_string();
    }
    let ports = |v: &[projekt_graph::PortDef]| {
        v.iter()
            .map(|p| p.nom.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    match (def.entrees.is_empty(), def.sorties.is_empty()) {
        (true, false) => format!("Source. Sorties : {}.", ports(&def.sorties)),
        (false, true) => format!("Entrées : {}.", ports(&def.entrees)),
        (false, false) => format!(
            "Entrées : {}. Sorties : {}.",
            ports(&def.entrees),
            ports(&def.sorties)
        ),
        (true, true) => def.libelle.clone(),
    }
}

/// Types proposés, groupés par catégorie d'affichage (ordre de `theme::CATEGORIES`), filtrés par
/// la recherche (libellé, identifiant, catégorie et description). Une catégorie vide est omise.
pub fn groupes<'a>(
    recherche: &str,
    defs: impl Iterator<Item = &'a NodeKindDef>,
    dans_composant: bool,
) -> Vec<(&'static str, Vec<&'a NodeKindDef>)> {
    let defs: Vec<&NodeKindDef> = defs
        .filter(|k| dans_composant || !composant::est_kind_port(&k.id))
        .collect();
    let q = recherche.trim();
    let trouves: Vec<&NodeKindDef> = if q.is_empty() {
        defs
    } else {
        let mut v = rechercher(q, defs.iter().copied());
        // La description compte aussi : « fichier », « vidéo », « particules ».
        let plie = q.to_lowercase();
        for d in &defs {
            if !v.iter().any(|x| x.id == d.id) && description(d).to_lowercase().contains(&plie) {
                v.push(d);
            }
        }
        v
    };
    let mut groupes: Vec<(&'static str, Vec<&NodeKindDef>)> = Vec::new();
    for categorie in theme::CATEGORIES {
        let mut v: Vec<&NodeKindDef> = trouves
            .iter()
            .copied()
            .filter(|k| theme::categorie(&k.id, &k.categorie) == categorie)
            .collect();
        if q.is_empty() {
            v.sort_by_key(|k| k.libelle.to_lowercase());
        }
        if !v.is_empty() {
            groupes.push((categorie, v));
        }
    }
    groupes
}

impl Catalogue {
    /// Affiche le panneau. `dans_composant` : proposer aussi les entrées et sorties de composant.
    pub fn afficher(&mut self, ui: &mut egui::Ui, dans_composant: bool) -> Option<Demande> {
        let mut demande = None;
        let champ = ui.add(
            egui::TextEdit::singleline(&mut self.recherche)
                .hint_text("Rechercher un nœud…")
                .desired_width(f32::INFINITY),
        );
        champ.clone().on_hover_text(
            "Cherche dans les noms, catégories et descriptions (Ctrl+B pour y revenir)",
        );
        if self.focus_recherche {
            self.focus_recherche = false;
            champ.request_focus();
        }
        ui.add_space(2.0);
        ui.label(
            RichText::new("Glissez un nœud vers l'éditeur, ou double-cliquez")
                .small()
                .color(theme::TEXTE_DOUX),
        );
        ui.add_space(4.0);
        let recherche = !self.recherche.trim().is_empty();
        let groupes = groupes(&self.recherche, registry().list(), dans_composant);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if groupes.is_empty() {
                    ui.add_space(8.0);
                    ui.weak("Aucun nœud ne correspond.");
                }
                for (categorie, defs) in &groupes {
                    let couleur = theme::couleur_categorie(categorie);
                    let ouvert = recherche || !self.repliees.contains(categorie);
                    // En-tête de catégorie : pastille de la couleur d'en-tête, nom, nombre.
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
                        couleur,
                    );
                    // Flèche de repli dessinée (aucune dépendance à une police de symboles).
                    let c = rect.left_center() + vec2(18.0, 0.0);
                    let fleche = if ouvert {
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
                        fleche,
                        theme::TEXTE_DOUX,
                        egui::Stroke::NONE,
                    ));
                    p.text(
                        rect.left_center() + vec2(30.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        categorie,
                        egui::FontId::proportional(13.5),
                        theme::TEXTE,
                    );
                    p.text(
                        rect.right_center() - vec2(6.0, 0.0),
                        egui::Align2::RIGHT_CENTER,
                        defs.len().to_string(),
                        egui::FontId::proportional(12.0),
                        theme::TEXTE_DOUX,
                    );
                    if rep
                        .on_hover_text(if ouvert {
                            "Replier la catégorie"
                        } else {
                            "Déplier la catégorie"
                        })
                        .clicked()
                        && !recherche
                        && !self.repliees.remove(categorie)
                    {
                        self.repliees.insert(categorie);
                    }
                    if !ouvert {
                        continue;
                    }
                    for def in defs {
                        if let Some(d) = ligne(ui, def, couleur) {
                            demande = Some(d);
                        }
                    }
                    ui.add_space(4.0);
                }
            });
        demande
    }
}

/// Une ligne de la bibliothèque : glissable, infobulle avec la description et les ports.
fn ligne(ui: &mut egui::Ui, def: &NodeKindDef, couleur: Color32) -> Option<Demande> {
    let (rect, rep) =
        ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click_and_drag());
    let p = ui.painter();
    if rep.hovered() || rep.dragged() {
        p.rect_filled(rect, 4.0, couleur.gamma_multiply(0.22));
    }
    p.circle_filled(rect.left_center() + vec2(14.0, 0.0), 3.5, couleur);
    p.text(
        rect.left_center() + vec2(26.0, 0.0),
        egui::Align2::LEFT_CENTER,
        &def.libelle,
        egui::FontId::proportional(13.5),
        theme::TEXTE,
    );
    let mut demande = None;
    if rep.drag_started() {
        egui::DragAndDrop::set_payload(ui.ctx(), GlisserNoeud(def.id.clone()));
    }
    if rep.double_clicked() {
        demande = Some(Demande::Ajouter(def.id.clone()));
    }
    if rep.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        fantome(ui.ctx(), &def.libelle, couleur);
    } else {
        rep.on_hover_ui(|ui| {
            ui.set_max_width(300.0);
            ui.label(RichText::new(&def.libelle).strong());
            ui.label(
                RichText::new(&def.id)
                    .small()
                    .monospace()
                    .color(theme::TEXTE_DOUX),
            );
            ui.add_space(2.0);
            ui.label(description(def));
            let ports = |v: &[projekt_graph::PortDef]| {
                v.iter()
                    .map(|p| format!("{} ({})", p.nom, theme::nom_type(p.type_)))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            if !def.entrees.is_empty() {
                ui.label(
                    RichText::new(format!("Entrées : {}", ports(&def.entrees)))
                        .small()
                        .color(theme::TEXTE_DOUX),
                );
            }
            if !def.sorties.is_empty() {
                ui.label(
                    RichText::new(format!("Sorties : {}", ports(&def.sorties)))
                        .small()
                        .color(theme::TEXTE_DOUX),
                );
            }
        });
    }
    demande
}

/// Étiquette qui suit le pointeur pendant un glisser (aperçu de ce qui sera créé).
fn fantome(ctx: &egui::Context, libelle: &str, couleur: Color32) {
    let Some(pos) = ctx.pointer_latest_pos() else {
        return;
    };
    egui::Area::new(egui::Id::unique("projekt-fantome-noeud"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos + vec2(14.0, 10.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(couleur)
                .corner_radius(egui::CornerRadius::same(5))
                .inner_margin(egui::Margin::symmetric(10, 5))
                .shadow(egui::Shadow {
                    offset: [0, 3],
                    blur: 10,
                    spread: 0,
                    color: Color32::from_black_alpha(130),
                })
                .show(ui, |ui| {
                    ui.label(RichText::new(libelle).color(theme::TEXTE_ENTETE));
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_type_a_une_description_et_une_categorie_coloree() {
        for def in registry().list() {
            assert!(!description(def).is_empty(), "{}", def.id);
            let c = theme::categorie(&def.id, &def.categorie);
            assert!(theme::CATEGORIES.contains(&c), "{} : {c}", def.id);
        }
    }

    #[test]
    fn les_groupes_suivent_l_ordre_des_categories_et_omettent_les_vides() {
        let g = groupes("", registry().list(), false);
        let noms: Vec<&str> = g.iter().map(|(c, _)| *c).collect();
        let mut attendu: Vec<&str> = theme::CATEGORIES.to_vec();
        attendu.retain(|c| noms.contains(c));
        assert_eq!(noms, attendu);
        assert!(noms.contains(&"3D") && noms.contains(&"Audio") && noms.contains(&"Texture"));
        // Sans composant ouvert, les ports de composant ne sont pas proposés.
        let tous: Vec<&str> = g
            .iter()
            .flat_map(|(_, v)| v.iter().map(|k| k.id.as_str()))
            .collect();
        assert!(tous.iter().all(|k| !composant::est_kind_port(k)));
        assert!(tous.contains(&"geometrie.cube") && tous.contains(&"audio.lecteur"));
    }

    #[test]
    fn la_recherche_trouve_par_nom_et_par_description() {
        let par_nom: Vec<&str> = groupes("flou", registry().list(), false)
            .iter()
            .flat_map(|(_, v)| v.iter().map(|k| k.id.as_str()))
            .collect();
        assert!(par_nom.contains(&"texture.flou"));
        let par_desc: Vec<&str> = groupes("glTF", registry().list(), false)
            .iter()
            .flat_map(|(_, v)| v.iter().map(|k| k.id.as_str()))
            .collect();
        assert!(par_desc.contains(&"geometrie.import_gltf"));
        assert!(groupes("zzzzqqq", registry().list(), false).is_empty());
    }
}
