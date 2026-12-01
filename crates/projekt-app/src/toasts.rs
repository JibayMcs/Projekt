//! Discreet notifications (toasts): replace the raw status bar messages. They
//! stack at the bottom right of the window, fade out on their own (faster for an information
//! than for an error) and close on click.

use std::time::{Duration, Instant};

use egui::{Align2, Color32, Frame, Margin, RichText, Sense, Stroke, vec2};

use crate::theme;

/// Maximum number of notifications shown at once (the oldest disappear).
const MAXIMUM: usize = 5;
/// Duration of the final fade.
const FADE: Duration = Duration::from_millis(450);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Success,
    Warning,
    Error,
}

impl Level {
    fn color(self) -> Color32 {
        match self {
            Level::Info => theme::ACCENT,
            Level::Success => theme::OK,
            Level::Warning => theme::WARNING,
            Level::Error => theme::ERROR,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Level::Info => "Information",
            Level::Success => "Fait",
            Level::Warning => "Attention",
            Level::Error => "Erreur",
        }
    }

    /// Display duration: an error stays longer, it is read more slowly.
    fn duration(self) -> Duration {
        match self {
            Level::Info | Level::Success => Duration::from_secs(4),
            Level::Warning => Duration::from_secs(7),
            Level::Error => Duration::from_secs(10),
        }
    }

    /// Guessed level of an application message (engine and project errors arrive
    /// as raw text).
    pub fn guess(text: &str) -> Level {
        let t = text.to_lowercase();
        let contains = |words: &[&str]| words.iter().any(|m| t.contains(m));
        if contains(&[
            "importé",
            "enregistré",
            "chargé",
            "copié",
            "ajouté",
            "créé",
            "ouvert :",
        ]) && !contains(&["erreur", "impossible", "échec"])
        {
            Level::Success
        } else if contains(&[
            "occupé",
            "attente",
            "indisponible",
            "avertissement",
            "ignoré",
            "pas de nœuds",
        ]) {
            Level::Warning
        } else if contains(&[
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
            Level::Error
        } else {
            Level::Info
        }
    }
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub text: String,
    pub level: Level,
    pub from: Instant,
    pub duration: Duration,
}

/// Queue of the current notifications.
#[derive(Default)]
pub struct Toasts {
    list: Vec<Toast>,
}

impl Toasts {
    pub fn push(&mut self, level: Level, text: impl Into<String>, now: Instant) {
        let text = text.into();
        // The same message coming back (an error repeated every frame) restarts its delay
        // instead of stacking.
        if let Some(t) = self
            .list
            .iter_mut()
            .find(|t| t.text == text && t.level == level)
        {
            t.from = now;
            return;
        }
        self.list.push(Toast {
            text,
            level,
            from: now,
            duration: level.duration(),
        });
        if self.list.len() > MAXIMUM {
            self.list.remove(0);
        }
    }

    /// Removes expired notifications.
    pub fn purge(&mut self, now: Instant) {
        self.list
            .retain(|t| now.duration_since(t.from) < t.duration + FADE);
    }

    pub fn list(&self) -> &[Toast] {
        &self.list
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Opacity of a notification: 1, then a fade during the last 450 ms.
    pub fn opacity(t: &Toast, now: Instant) -> f32 {
        let age = now.duration_since(t.from);
        if age <= t.duration {
            1.0
        } else {
            (1.0 - (age - t.duration).as_secs_f32() / FADE.as_secs_f32()).clamp(0.0, 1.0)
        }
    }

    /// Draws the stack at the bottom right. A click on a notification closes it; hovering a
    /// notification pauses its delay (while it is read).
    pub fn show(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.purge(now);
        if self.list.is_empty() {
            return;
        }
        let mut close = None;
        let mut hovered = None;
        egui::Area::new(egui::Id::unique("projekt-toasts"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -40.0))
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                for (i, t) in self.list.iter().enumerate().rev() {
                    let color = t.level.color();
                    let opacity = Self::opacity(t, now);
                    let response = ui
                        .scope(|ui| {
                            ui.set_opacity(opacity);
                            Frame::new()
                                .fill(Color32::from_rgb(32, 34, 41))
                                .stroke(Stroke::new(1.0, theme::BORDER))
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
                                            RichText::new(t.level.title())
                                                .small()
                                                .strong()
                                                .color(color),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&t.text).color(theme::TEXT),
                                            )
                                            .wrap(),
                                        );
                                    });
                                })
                                .response
                        })
                        .inner;
                    // Colored strip on the left: the level reads at a glance.
                    let r = response.rect;
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(r.min, egui::pos2(r.min.x + 3.5, r.max.y))
                            .shrink2(vec2(0.0, 1.0)),
                        egui::CornerRadius { nw: 7, sw: 7, ne: 0, se: 0 },
                        color.gamma_multiply(opacity),
                    );
                    let response = ui.interact(r, egui::Id::unique(("toast", i)), Sense::click());
                    if response.hovered() {
                        hovered = Some(i);
                    }
                    if response.clicked() {
                        close = Some(i);
                    }
                    response.on_hover_text("Cliquer pour fermer");
                }
            });
        if let Some(i) = hovered
            && let Some(t) = self.list.get_mut(i)
        {
            t.from = now;
        }
        if let Some(i) = close
            && i < self.list.len()
        {
            self.list.remove(i);
        }
        // The fade must animate even if nothing else moves.
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_message_does_not_stack() {
        let t0 = Instant::now();
        let mut t = Toasts::default();
        t.push(Level::Error, "boom", t0);
        t.push(Level::Error, "boom", t0 + Duration::from_secs(1));
        assert_eq!(t.list().len(), 1);
        assert_eq!(t.list()[0].from, t0 + Duration::from_secs(1));
        t.push(Level::Info, "boom", t0);
        assert_eq!(t.list().len(), 2);
    }

    #[test]
    fn the_stack_is_bounded_and_notifications_expire() {
        let t0 = Instant::now();
        let mut t = Toasts::default();
        for i in 0..8 {
            t.push(Level::Info, format!("message {i}"), t0);
        }
        assert_eq!(t.list().len(), MAXIMUM);
        assert_eq!(t.list()[0].text, "message 3");
        t.purge(t0 + Duration::from_secs(3));
        assert_eq!(t.list().len(), MAXIMUM);
        t.purge(t0 + Duration::from_secs(5));
        assert!(t.is_empty());
    }

    #[test]
    fn an_error_lasts_longer_than_an_information() {
        assert!(Level::Error.duration() > Level::Info.duration());
        let t0 = Instant::now();
        let t = Toast {
            text: "x".into(),
            level: Level::Info,
            from: t0,
            duration: Level::Info.duration(),
        };
        assert_eq!(Toasts::opacity(&t, t0 + Duration::from_secs(1)), 1.0);
        let fade = Toasts::opacity(&t, t0 + Level::Info.duration() + FADE / 2);
        assert!((0.4..0.6).contains(&fade), "{fade}");
        assert_eq!(Toasts::opacity(&t, t0 + Duration::from_secs(60)), 0.0);
    }

    #[test]
    fn the_level_is_guessed_from_the_text() {
        assert_eq!(Level::guess("Composant importé : Flou"), Level::Success);
        assert_eq!(
            Level::guess("lecture de /tmp/a.projekt : fichier introuvable"),
            Level::Error
        );
        assert_eq!(
            Level::guess("Autre instance : port MCP occupé"),
            Level::Warning
        );
        assert_eq!(
            Level::guess("Le presse-papiers ne contient pas de nœuds Projekt"),
            Level::Warning
        );
        assert_eq!(Level::guess("Bonjour"), Level::Info);
    }
}
