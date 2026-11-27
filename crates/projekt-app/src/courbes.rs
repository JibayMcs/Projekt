//! Historique des canaux des nœuds Canaux, pour les petites courbes défilantes de l'éditeur.

use std::collections::{HashMap, VecDeque};

use egui::{Color32, Pos2, Stroke, Vec2, pos2};
use projekt_graph::NodeId;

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

const COULEURS: [Color32; 6] = [
    Color32::from_rgb(90, 200, 120),
    Color32::from_rgb(240, 170, 60),
    Color32::from_rgb(110, 170, 250),
    Color32::from_rgb(240, 100, 140),
    Color32::from_rgb(190, 130, 240),
    Color32::from_rgb(120, 220, 220),
];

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

/// Dessine les courbes du nœud dans une zone de `taille`, la plus récente à droite. `ech` est
/// l'échelle du dessin (épaisseurs et marges), celle de l'éditeur.
pub fn dessiner(ui: &mut egui::Ui, taille: Vec2, series: &[(String, Serie)], maintenant: f32, ech: f32) {
    let (zone, _) = ui.allocate_exact_size(taille, egui::Sense::hover());
    let p = ui.painter_at(zone);
    p.rect_filled(zone, 2.0 * ech, Color32::from_gray(18));
    let (min, max) = bornes(series);
    let vers_ecran = |t: f32, v: f32| -> Pos2 {
        let x = zone.right() - (maintenant - t) / FENETRE * zone.width();
        let y = zone.bottom() - 2.0 * ech - (v - min) / (max - min) * (zone.height() - 4.0 * ech);
        pos2(x, y)
    };
    if min < 0.0 && max > 0.0 {
        let y = vers_ecran(maintenant, 0.0).y;
        p.line_segment([pos2(zone.left(), y), pos2(zone.right(), y)], Stroke::new(ech, Color32::from_gray(60)));
    }
    for (i, (_, s)) in series.iter().enumerate() {
        let points: Vec<Pos2> = s.iter().map(|(t, v)| vers_ecran(*t, *v)).collect();
        if points.len() >= 2 {
            p.add(egui::Shape::line(points, Stroke::new(1.3 * ech, COULEURS[i % COULEURS.len()])));
        }
    }
    // Légende : nom et valeur courante de chaque canal.
    for (i, (nom, s)) in series.iter().enumerate().take(6) {
        let v = s.back().map_or(0.0, |(_, v)| *v);
        let c = COULEURS[i % COULEURS.len()];
        ui.label(egui::RichText::new(format!("{nom} {v:+.2}")).small().color(c));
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
