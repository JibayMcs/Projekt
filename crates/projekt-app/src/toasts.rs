//! Discreet notifications (toasts): replace the raw status bar messages. They
//! stack at the bottom right of the window, fade out on their own (faster for an information
//! than for an error) and close on click.

use std::time::{Duration, Instant};

use egui::{Align2, Color32, Margin, RichText, Sense, Vec2, vec2};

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
            Level::Info => theme::label_of("toast.title.info"),
            Level::Success => theme::label_of("toast.title.success"),
            Level::Warning => theme::label_of("toast.title.warning"),
            Level::Error => theme::label_of("toast.title.error"),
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
        // Keywords of each level: texts of the catalog, separated by `|`.
        let contains = |key: &str| projekt_i18n::raw(key).split('|').any(|m| t.contains(m));
        if contains("toast.guess.success") && !contains("toast.guess.failure_markers") {
            Level::Success
        } else if contains("toast.guess.warning") {
            Level::Warning
        } else if contains("toast.guess.error") {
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
    /// Distance of the stack from the right and bottom edges of the window, given for one frame
    /// (`frame` number) by the editor chrome: the stack then sits above the status bar and left
    /// of the parameters panel. Without it (performance view), the stack keeps a margin of the
    /// window corner.
    insets: Option<(u64, Vec2)>,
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

    /// Places the stack, for the frame `frame` only, `insets` away from the right and bottom
    /// edges of the window.
    pub fn set_insets(&mut self, frame: u64, insets: Vec2) {
        self.insets = Some((frame, insets));
    }

    /// Withdraws the notifications whose text matches: their information is shown elsewhere,
    /// permanently (the status bar).
    pub fn withdraw(&mut self, shown_elsewhere: impl Fn(&str) -> bool) {
        self.list.retain(|t| !shown_elsewhere(&t.text));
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
        let insets = match self.insets {
            Some((frame, insets)) if frame == ctx.cumulative_frame_nr() => insets,
            _ => vec2(theme::SPACE_M, theme::SPACE_M),
        };
        // Room for the colored strip on the left, inside the margin of the frame.
        let strip = theme::SPACE_XS;
        let frame = theme::frame_popup().inner_margin(Margin {
            left: (theme::SPACE_M + strip) as i8,
            right: theme::SPACE_M as i8,
            top: theme::SPACE_M as i8,
            bottom: theme::SPACE_M as i8,
        });
        let inner_width = theme::TOAST_WIDTH - 2.0 * theme::SPACE_M - strip;
        egui::Area::new(egui::Id::unique("projekt-toasts"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::RIGHT_BOTTOM, -insets)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = theme::SPACE_S;
                for (i, t) in self.list.iter().enumerate().rev() {
                    let color = t.level.color();
                    let opacity = Self::opacity(t, now);
                    let response = ui
                        .scope(|ui| {
                            ui.set_opacity(opacity);
                            frame
                                .show(ui, |ui| {
                                    ui.set_width(inner_width);
                                    ui.spacing_mut().item_spacing.y = theme::SPACE_2XS;
                                    ui.label(RichText::new(t.level.title()).small().strong().color(color));
                                    ui.add(egui::Label::new(RichText::new(&t.text).color(theme::TEXT)).wrap());
                                })
                                .response
                        })
                        .inner;
                    // Colored strip on the left: the level reads at a glance.
                    let r = response.rect;
                    let radius = theme::RADIUS;
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(r.min, egui::pos2(r.min.x + strip, r.max.y)),
                        egui::CornerRadius { nw: radius, sw: radius, ne: 0, se: 0 },
                        color.gamma_multiply(opacity),
                    );
                    let response = ui.interact(r, egui::Id::unique(("toast", i)), Sense::click());
                    if response.hovered() {
                        hovered = Some(i);
                    }
                    if response.clicked() {
                        close = Some(i);
                    }
                    response.on_hover_text(projekt_i18n::t!("toast.close_hint"));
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
    fn a_message_shown_elsewhere_is_withdrawn() {
        let t0 = Instant::now();
        let mut t = Toasts::default();
        t.push(Level::Warning, "Autre instance : port MCP occupé", t0);
        t.push(Level::Error, "boom", t0);
        t.withdraw(|text| text.starts_with("Autre instance"));
        assert_eq!(t.list().len(), 1);
        assert_eq!(t.list()[0].text, "boom");
    }

    #[test]
    fn insets_are_recorded_with_their_frame() {
        let mut t = Toasts::default();
        assert!(t.insets.is_none());
        t.set_insets(7, vec2(300.0, 40.0));
        assert_eq!(t.insets, Some((7, vec2(300.0, 40.0))));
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
