//! Notifications discrètes (toasts) : remplacent les messages bruts de la barre d'état. Elles
//! s'empilent en bas à droite de la fenêtre, s'effacent seules (plus vite pour une information
//! que pour une erreur) et se ferment d'un clic.

use std::time::{Duration, Instant};

use egui::{Align2, Color32, Frame, Margin, RichText, Sense, Stroke, vec2};

use crate::theme;

/// Nombre maximal de notifications affichées en même temps (les plus anciennes disparaissent).
const MAXIMUM: usize = 5;
/// Durée du fondu final.
const FONDU: Duration = Duration::from_millis(450);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Niveau {
    Info,
    Succes,
    Avertissement,
    Erreur,
}

impl Niveau {
    fn couleur(self) -> Color32 {
        match self {
            Niveau::Info => theme::ACCENT,
            Niveau::Succes => theme::OK,
            Niveau::Avertissement => theme::AVERTISSEMENT,
            Niveau::Erreur => theme::ERREUR,
        }
    }

    fn titre(self) -> &'static str {
        match self {
            Niveau::Info => "Information",
            Niveau::Succes => "Fait",
            Niveau::Avertissement => "Attention",
            Niveau::Erreur => "Erreur",
        }
    }

    /// Durée d'affichage : une erreur reste plus longtemps, elle se lit plus lentement.
    fn duree(self) -> Duration {
        match self {
            Niveau::Info | Niveau::Succes => Duration::from_secs(4),
            Niveau::Avertissement => Duration::from_secs(7),
            Niveau::Erreur => Duration::from_secs(10),
        }
    }

    /// Niveau deviné d'un message de l'application (les erreurs du moteur et du projet arrivent
    /// comme du texte brut).
    pub fn deviner(texte: &str) -> Niveau {
        let t = texte.to_lowercase();
        let contient = |mots: &[&str]| mots.iter().any(|m| t.contains(m));
        if contient(&[
            "importé",
            "enregistré",
            "chargé",
            "copié",
            "ajouté",
            "créé",
            "ouvert :",
        ]) && !contient(&["erreur", "impossible", "échec"])
        {
            Niveau::Succes
        } else if contient(&[
            "occupé",
            "attente",
            "indisponible",
            "avertissement",
            "ignoré",
            "pas de nœuds",
        ]) {
            Niveau::Avertissement
        } else if contient(&[
            "introuvable",
            "invalide",
            "illisible",
            "lecture de",
            "écriture de",
            "inconnu",
            "impossible",
            "erreur",
            "échec",
            "n'existe pas",
            "refus",
        ]) {
            Niveau::Erreur
        } else {
            Niveau::Info
        }
    }
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub texte: String,
    pub niveau: Niveau,
    pub depuis: Instant,
    pub duree: Duration,
}

/// File des notifications en cours.
#[derive(Default)]
pub struct Toasts {
    liste: Vec<Toast>,
}

impl Toasts {
    pub fn pousser(&mut self, niveau: Niveau, texte: impl Into<String>, maintenant: Instant) {
        let texte = texte.into();
        // Le même message qui revient (une erreur répétée à chaque image) relance son délai au
        // lieu de s'empiler.
        if let Some(t) = self
            .liste
            .iter_mut()
            .find(|t| t.texte == texte && t.niveau == niveau)
        {
            t.depuis = maintenant;
            return;
        }
        self.liste.push(Toast {
            texte,
            niveau,
            depuis: maintenant,
            duree: niveau.duree(),
        });
        if self.liste.len() > MAXIMUM {
            self.liste.remove(0);
        }
    }

    /// Retire les notifications expirées.
    pub fn purger(&mut self, maintenant: Instant) {
        self.liste
            .retain(|t| maintenant.duration_since(t.depuis) < t.duree + FONDU);
    }

    pub fn liste(&self) -> &[Toast] {
        &self.liste
    }

    pub fn est_vide(&self) -> bool {
        self.liste.is_empty()
    }

    /// Opacité d'une notification : 1 puis fondu pendant les dernières 450 ms.
    pub fn opacite(t: &Toast, maintenant: Instant) -> f32 {
        let age = maintenant.duration_since(t.depuis);
        if age <= t.duree {
            1.0
        } else {
            (1.0 - (age - t.duree).as_secs_f32() / FONDU.as_secs_f32()).clamp(0.0, 1.0)
        }
    }

    /// Dessine la pile en bas à droite. Un clic sur une notification la ferme ; survoler une
    /// notification suspend son délai (le temps de la lire).
    pub fn afficher(&mut self, ctx: &egui::Context) {
        let maintenant = Instant::now();
        self.purger(maintenant);
        if self.liste.is_empty() {
            return;
        }
        let mut fermer = None;
        let mut survolee = None;
        egui::Area::new(egui::Id::unique("projekt-toasts"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -40.0))
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                for (i, t) in self.liste.iter().enumerate().rev() {
                    let couleur = t.niveau.couleur();
                    let opacite = Self::opacite(t, maintenant);
                    let reponse = ui
                        .scope(|ui| {
                            ui.set_opacity(opacite);
                            Frame::new()
                                .fill(Color32::from_rgb(32, 34, 41))
                                .stroke(Stroke::new(1.0, theme::BORD))
                                .corner_radius(egui::CornerRadius::same(7))
                                .inner_margin(Margin {
                                    left: 12,
                                    right: 12,
                                    top: 8,
                                    bottom: 9,
                                })
                                .shadow(egui::Shadow {
                                    offset: [0, 4],
                                    blur: 14,
                                    spread: 0,
                                    color: Color32::from_black_alpha(120),
                                })
                                .show(ui, |ui| {
                                    ui.set_min_width(260.0);
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(t.niveau.titre())
                                                .small()
                                                .strong()
                                                .color(couleur),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&t.texte).color(theme::TEXTE),
                                            )
                                            .wrap(),
                                        );
                                    });
                                })
                                .response
                        })
                        .inner;
                    // Liseré de couleur à gauche : le niveau se lit d'un coup d'œil.
                    let r = reponse.rect;
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(r.min, egui::pos2(r.min.x + 3.5, r.max.y))
                            .shrink2(vec2(0.0, 1.0)),
                        egui::CornerRadius {
                            nw: 7,
                            sw: 7,
                            ne: 0,
                            se: 0,
                        },
                        couleur.gamma_multiply(opacite),
                    );
                    let reponse = ui.interact(r, egui::Id::unique(("toast", i)), Sense::click());
                    if reponse.hovered() {
                        survolee = Some(i);
                    }
                    if reponse.clicked() {
                        fermer = Some(i);
                    }
                    reponse.on_hover_text("Cliquer pour fermer");
                }
            });
        if let Some(i) = survolee
            && let Some(t) = self.liste.get_mut(i)
        {
            t.depuis = maintenant;
        }
        if let Some(i) = fermer
            && i < self.liste.len()
        {
            self.liste.remove(i);
        }
        // Le fondu doit s'animer même si rien d'autre ne bouge.
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_meme_message_ne_s_empile_pas() {
        let t0 = Instant::now();
        let mut t = Toasts::default();
        t.pousser(Niveau::Erreur, "boum", t0);
        t.pousser(Niveau::Erreur, "boum", t0 + Duration::from_secs(1));
        assert_eq!(t.liste().len(), 1);
        assert_eq!(t.liste()[0].depuis, t0 + Duration::from_secs(1));
        t.pousser(Niveau::Info, "boum", t0);
        assert_eq!(t.liste().len(), 2);
    }

    #[test]
    fn la_pile_est_bornee_et_les_notifications_expirent() {
        let t0 = Instant::now();
        let mut t = Toasts::default();
        for i in 0..8 {
            t.pousser(Niveau::Info, format!("message {i}"), t0);
        }
        assert_eq!(t.liste().len(), MAXIMUM);
        assert_eq!(t.liste()[0].texte, "message 3");
        t.purger(t0 + Duration::from_secs(3));
        assert_eq!(t.liste().len(), MAXIMUM);
        t.purger(t0 + Duration::from_secs(5));
        assert!(t.est_vide());
    }

    #[test]
    fn une_erreur_dure_plus_longtemps_qu_une_information() {
        assert!(Niveau::Erreur.duree() > Niveau::Info.duree());
        let t0 = Instant::now();
        let t = Toast {
            texte: "x".into(),
            niveau: Niveau::Info,
            depuis: t0,
            duree: Niveau::Info.duree(),
        };
        assert_eq!(Toasts::opacite(&t, t0 + Duration::from_secs(1)), 1.0);
        let fondu = Toasts::opacite(&t, t0 + Niveau::Info.duree() + FONDU / 2);
        assert!((0.4..0.6).contains(&fondu), "{fondu}");
        assert_eq!(Toasts::opacite(&t, t0 + Duration::from_secs(60)), 0.0);
    }

    #[test]
    fn le_niveau_est_devine_du_texte() {
        assert_eq!(Niveau::deviner("Composant importé : Flou"), Niveau::Succes);
        assert_eq!(
            Niveau::deviner("lecture de /tmp/a.projekt : fichier introuvable"),
            Niveau::Erreur
        );
        assert_eq!(
            Niveau::deviner("Autre instance : port MCP occupé"),
            Niveau::Avertissement
        );
        assert_eq!(
            Niveau::deviner("Le presse-papiers ne contient pas de nœuds Projekt"),
            Niveau::Avertissement
        );
        assert_eq!(Niveau::deviner("Bonjour"), Niveau::Info);
    }
}
