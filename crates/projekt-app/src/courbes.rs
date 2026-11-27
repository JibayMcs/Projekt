//! Historique des canaux des nœuds Canaux, pour les petites courbes défilantes de l'éditeur.

use std::collections::{HashMap, VecDeque};

use egui::{Align2, Color32, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use projekt_graph::NodeId;

use crate::theme;

/// Durée de l'historique conservé (secondes).
pub const FENETRE: f32 = 5.0;
/// Garde-fou : points conservés par canal.
const MAX_POINTS: usize = 1200;

/// Série d'un canal : (temps, valeur).
type Serie = VecDeque<(f32, f32)>;

#[derive(Default)]
pub struct HistoriqueCanaux {
    noeuds: HashMap<NodeId, Vec<(String, Serie)>>,
}

impl HistoriqueCanaux {
    /// Ajoute les valeurs courantes d'un nœud à l'instant `t` et oublie ce qui dépasse la fenêtre.
    /// Les canaux qui disparaissent ou changent de nom sont retirés.
    pub fn enregistrer(&mut self, node: NodeId, t: f32, canaux: &[(String, f32)]) {
        if canaux.is_empty() {
            self.noeuds.remove(&node);
            return;
        }
        let series = self.noeuds.entry(node).or_default();
        series.retain(|(nom, _)| canaux.iter().any(|(n, _)| n == nom));
        for (nom, v) in canaux {
            if !v.is_finite() {
                continue;
            }
            let i = match series.iter().position(|(n, _)| n == nom) {
                Some(i) => i,
                None => {
                    series.push((nom.clone(), Serie::new()));
                    series.len() - 1
                }
            };
            let s = &mut series[i].1;
            // Retour en arrière du temps (nouveau moteur) : on repart de zéro.
            if s.back().is_some_and(|(dt, _)| *dt > t) {
                s.clear();
            }
            s.push_back((t, *v));
            while s.front().is_some_and(|(dt, _)| t - *dt > FENETRE) || s.len() > MAX_POINTS {
                s.pop_front();
            }
        }
    }

    /// Oublie les nœuds qui ne font plus partie du graphe.
    pub fn garder(&mut self, existe: impl Fn(NodeId) -> bool) {
        self.noeuds.retain(|n, _| existe(*n));
    }

    pub fn series(&self, node: NodeId) -> &[(String, Serie)] {
        self.noeuds.get(&node).map_or(&[], Vec::as_slice)
    }
}

/// Couleurs des canaux (une par série, en boucle).
const COULEURS: [Color32; 6] = [
    Color32::from_rgb(98, 214, 132),
    Color32::from_rgb(244, 176, 68),
    Color32::from_rgb(112, 172, 250),
    Color32::from_rgb(244, 104, 146),
    Color32::from_rgb(196, 138, 244),
    Color32::from_rgb(122, 224, 224),
];

/// Canaux listés dans la légende d'un nœud (les autres sont résumés par « + N »).
const LEGENDE_MAX: usize = 12;

/// Bornes communes de toutes les séries (un peu élargies ; ±1 si tout est plat).
pub fn bornes(series: &[(String, Serie)]) -> (f32, f32) {
    let (mut min, mut max) = (f32::MAX, f32::MIN);
    for (_, s) in series {
        for (_, v) in s {
            min = min.min(*v);
            max = max.max(*v);
        }
    }
    if min > max {
        return (-1.0, 1.0);
    }
    if max - min < 1e-4 {
        return (min - 1.0, max + 1.0);
    }
    let marge = (max - min) * 0.08;
    (min - marge, max + marge)
}

/// Dessine les courbes du nœud dans une zone de `taille`, la plus récente à droite, puis la
/// légende (nom et valeur courante de chaque canal) sur une ou deux colonnes de la même largeur.
/// `ech` est l'échelle du dessin (épaisseurs et marges), celle de l'éditeur.
pub fn dessiner(ui: &mut egui::Ui, taille: Vec2, series: &[(String, Serie)], maintenant: f32, ech: f32) {
    let (zone, _) = ui.allocate_exact_size(taille, egui::Sense::hover());
    let p = ui.painter_at(zone.expand(ech));
    p.rect_filled(zone, 3.0 * ech, theme::FOND_CREUX);
    let (min, max) = bornes(series);
    let vers_ecran = |t: f32, v: f32| -> Pos2 {
        let x = zone.right() - (maintenant - t) / FENETRE * zone.width();
        let y = zone.bottom() - 3.0 * ech - (v - min) / (max - min) * (zone.height() - 6.0 * ech);
        pos2(x, y)
    };
    // Repères : zéro (s'il est dans la plage) et quatre graduations très discrètes.
    for i in 1..4 {
        let y = zone.top() + zone.height() * i as f32 / 4.0;
        p.line_segment([pos2(zone.left(), y), pos2(zone.right(), y)], Stroke::new(ech * 0.6, theme::GRILLE));
    }
    if min < 0.0 && max > 0.0 {
        let y = vers_ecran(maintenant, 0.0).y;
        p.line_segment([pos2(zone.left(), y), pos2(zone.right(), y)], Stroke::new(ech, Color32::from_gray(70)));
    }
    for (i, (_, s)) in series.iter().enumerate() {
        let points: Vec<Pos2> = s.iter().map(|(t, v)| vers_ecran(*t, *v)).collect();
        if points.len() >= 2 {
            p.add(egui::Shape::line(points, Stroke::new(1.6 * ech, COULEURS[i % COULEURS.len()])));
        }
    }
    p.rect_stroke(zone, 3.0 * ech, Stroke::new(ech, theme::BORD), egui::StrokeKind::Inside);

    // Légende : une colonne jusqu'à 4 canaux, deux au-delà.
    let affiches = series.len().min(LEGENDE_MAX);
    let colonnes = if series.len() <= 4 { 1 } else { 2 };
    let police = egui::TextStyle::Small.resolve(ui.style());
    let hauteur = ui.fonts_mut(|f| f.row_height(&police)) + 2.0 * ech;
    let largeur_cellule = (taille.x - 8.0 * ech * (colonnes - 1) as f32) / colonnes as f32;
    let lignes = affiches.div_ceil(colonnes);
    let (legende, _) = ui.allocate_exact_size(vec2(taille.x, hauteur * lignes as f32), egui::Sense::hover());
    let p = ui.painter_at(legende);
    let max_nom = if colonnes == 1 { 22 } else { 7 };
    for (i, (nom, s)) in series.iter().enumerate().take(affiches) {
        let (col, ligne) = (i % colonnes, i / colonnes);
        let x0 = legende.left() + col as f32 * (largeur_cellule + 8.0 * ech);
        let cellule = Rect::from_min_size(pos2(x0, legende.top() + ligne as f32 * hauteur), vec2(largeur_cellule, hauteur));
        let couleur = COULEURS[i % COULEURS.len()];
        let v = s.back().map_or(0.0, |(_, v)| *v);
        p.circle_filled(pos2(cellule.left() + 3.5 * ech, cellule.center().y), 2.6 * ech, couleur);
        p.text(
            pos2(cellule.left() + 9.0 * ech, cellule.center().y),
            Align2::LEFT_CENTER,
            theme::tronquer(nom, max_nom),
            police.clone(),
            theme::TEXTE_DOUX,
        );
        p.text(pos2(cellule.right(), cellule.center().y), Align2::RIGHT_CENTER, theme::format_valeur(v), police.clone(), couleur);
    }
    if series.len() > affiches {
        ui.label(egui::RichText::new(format!("+ {} autres canaux", series.len() - affiches)).small().color(theme::TEXTE_DOUX));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(v: f32) -> Vec<(String, f32)> {
        vec![("a".into(), v), ("b".into(), -v)]
    }

    #[test]
    fn l_historique_ne_garde_que_quelques_secondes() {
        let mut h = HistoriqueCanaux::default();
        let n = NodeId(1);
        for i in 0..200 {
            h.enregistrer(n, i as f32 * 0.1, &c(i as f32));
        }
        let s = h.series(n);
        assert_eq!(s.len(), 2);
        let premier = s[0].1.front().unwrap().0;
        let dernier = s[0].1.back().unwrap().0;
        assert!(dernier - premier <= FENETRE + 1e-3);
        assert!(s[0].1.len() > 40 && s[0].1.len() <= 52);
    }

    #[test]
    fn les_canaux_disparus_et_les_noeuds_supprimes_sont_oublies() {
        let mut h = HistoriqueCanaux::default();
        h.enregistrer(NodeId(1), 0.0, &c(1.0));
        h.enregistrer(NodeId(2), 0.0, &c(1.0));
        h.enregistrer(NodeId(1), 0.1, &[("a".into(), 2.0)]);
        assert_eq!(h.series(NodeId(1)).len(), 1);
        h.garder(|n| n == NodeId(2));
        assert!(h.series(NodeId(1)).is_empty());
        h.enregistrer(NodeId(2), 0.2, &[]);
        assert!(h.series(NodeId(2)).is_empty());
    }

    #[test]
    fn le_temps_qui_recule_repart_de_zero_et_les_bornes_sont_sures() {
        let mut h = HistoriqueCanaux::default();
        h.enregistrer(NodeId(1), 10.0, &c(1.0));
        h.enregistrer(NodeId(1), 0.5, &c(2.0));
        assert_eq!(h.series(NodeId(1))[0].1.len(), 1);
        assert_eq!(bornes(&[]), (-1.0, 1.0));
        let (min, max) = bornes(h.series(NodeId(1)));
        assert!(min < -2.0 && max > 2.0);
        // Une valeur non finie est ignorée.
        h.enregistrer(NodeId(1), 0.6, &[("a".into(), f32::NAN), ("b".into(), 1.0)]);
        assert_eq!(h.series(NodeId(1))[0].1.len(), 1);
    }
}
