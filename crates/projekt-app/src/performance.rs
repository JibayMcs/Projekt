//! Coût GPU réel : lignes triées du panneau Performance, couleurs des badges et rapport du MCP.
//!
//! Les temps viennent des requêtes de temps de wgpu (voir `projekt_engine::MesureGpu`), lues
//! sans attente avec une ou deux images de retard.

use eframe::egui::{self, Color32, RichText};
use projekt_engine::Engine;
use projekt_graph::{Graph, NodeId};
use serde_json::{Value, json};

/// Budget d'une image à 60 i/s, en millisecondes.
pub const BUDGET_MS: f32 = 1000.0 / 60.0;

/// Un nœud et son coût GPU.
#[derive(Debug, Clone, PartialEq)]
pub struct LigneCout {
    pub id: NodeId,
    pub nom: String,
    pub kind: String,
    pub ms: f32,
    /// Part du budget d'une image (1,0 = 16,7 ms).
    pub part: f32,
}

/// Part du budget d'une image que représente un temps en millisecondes.
pub fn part_budget(ms: f32) -> f32 {
    ms / BUDGET_MS
}

/// Couleur du badge selon la part du budget : vert sous 10 %, orange sous 30 %, rouge au-delà.
pub fn couleur_part(part: f32) -> Color32 {
    if part < 0.10 {
        crate::theme::OK
    } else if part < 0.30 {
        crate::theme::AVERTISSEMENT
    } else {
        crate::theme::ERREUR_TEXTE
    }
}

/// Texte d'un coût (« 0.42 ms »).
pub fn texte_ms(ms: f32) -> String {
    format!("{ms:.2} ms")
}

/// Coûts GPU des nœuds du graphe, du plus coûteux au moins coûteux.
pub fn lignes(graphe: &Graph, moteur: &Engine) -> Vec<LigneCout> {
    moteur
        .gpu_costs()
        .into_iter()
        .filter_map(|(id, d)| {
            let n = graphe.node(id)?;
            let ms = d.as_secs_f32() * 1000.0;
            Some(LigneCout { id, nom: n.name.clone(), kind: n.kind.clone(), ms, part: part_budget(ms) })
        })
        .collect()
}

/// Rapport de l'outil MCP `get_performance`.
pub fn rapport(graphe: &Graph, moteur: &Engine) -> Value {
    let noeuds: Vec<Value> = lignes(graphe, moteur)
        .iter()
        .map(|l| json!({ "noeud": l.id.0, "nom": l.nom, "type": l.kind, "gpu_ms": l.ms, "part_du_budget": l.part }))
        .collect();
    json!({
        "disponible": moteur.gpu_timing_available(),
        "mode": moteur.gpu_timing_mode(),
        "budget_image_ms": BUDGET_MS,
        "gpu_image_ms": moteur.gpu_frame().map(|d| d.as_secs_f32() * 1000.0),
        "cadence_sortie_ips": moteur.output_frame_rate(),
        "noeuds": noeuds,
    })
}

/// Contenu du panneau Performance. Renvoie le nœud cliqué, à sélectionner.
pub fn panneau(ui: &mut egui::Ui, graphe: &Graph, moteur: &Engine, fps_interface: f32) -> Option<NodeId> {
    if !moteur.gpu_timing_available() {
        ui.label(RichText::new("Mesure GPU indisponible").strong().color(crate::theme::AVERTISSEMENT));
        ui.weak("Ce GPU ou ce pilote ne gère pas les requêtes de temps (TIMESTAMP_QUERY).");
        return None;
    }
    let total = moteur.gpu_frame().map(|d| d.as_secs_f32() * 1000.0);
    ui.horizontal(|ui| {
        ui.label("GPU des nœuds recalculés :");
        match total {
            Some(ms) => ui.label(RichText::new(texte_ms(ms)).monospace().color(couleur_part(part_budget(ms)))),
            None => ui.weak("mesure en cours"),
        };
    });
    ui.horizontal(|ui| {
        ui.label("Cadence de la sortie :");
        ui.label(RichText::new(format!("{:.0} i/s", moteur.output_frame_rate())).monospace());
        ui.weak(format!("(interface : {fps_interface:.0} i/s)"));
    });
    ui.weak(format!("Mode : {}. Budget : {:.1} ms par image à 60 i/s.", moteur.gpu_timing_mode(), BUDGET_MS));
    if moteur.gpu_timing_mode() == projekt_engine::PASS_MODE {
        ui.weak("Mode de repli : chaque marqueur est une passe de calcul vide, son coût et les bulles de pipeline entrent dans les durées par nœud.");
    }
    if moteur.gpu_timing_failures() > 0 {
        ui.label(
            RichText::new(format!("Relectures GPU échouées : {} (mesure poursuivie)", moteur.gpu_timing_failures()))
                .color(crate::theme::AVERTISSEMENT),
        );
    }
    ui.separator();
    let mut clique = None;
    let lignes = lignes(graphe, moteur);
    if lignes.is_empty() {
        ui.weak("Aucune mesure pour l'instant.");
    }
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("performance_noeuds").num_columns(3).spacing([14.0, 3.0]).striped(true).show(ui, |ui| {
            for l in &lignes {
                let r = ui.selectable_label(false, &l.nom).on_hover_text(format!("{} (nœud {})", l.kind, l.id.0));
                if r.clicked() {
                    clique = Some(l.id);
                }
                ui.label(RichText::new(texte_ms(l.ms)).monospace().color(couleur_part(l.part)));
                ui.label(RichText::new(format!("{:.0} %", l.part * 100.0)).monospace().weak());
                ui.end_row();
            }
        });
    });
    clique
}
