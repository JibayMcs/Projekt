//! Black windows over the projectors that are not being measured: their light would be read as
//! the one of the projector being measured.

use std::time::Instant;

use egui::{Color32, Key, Modifiers, ViewportBuilder, ViewportId, WindowLevel, pos2, vec2};
use projekt_i18n::t;

use super::super::projection::{OPENING, PLACING, Stop, covers};
use crate::screens::Screen;

/// A black window over a screen.
struct Cover {
    screen: Screen,
    /// Index of the screen in the detected list, and other numbers tried since.
    index: usize,
    tries: usize,
    covered: bool,
}

pub struct Blackout {
    covers: Vec<Cover>,
    /// Number of screens.
    count: usize,
    opened: Instant,
}

impl Blackout {
    /// `indices`: the screens to cover, in the list of `screens`.
    pub fn new(ctx: &egui::Context, screens: &[Screen], indices: impl Iterator<Item = usize>) -> Self {
        let covers = indices.map(|index| Cover { screen: screens[index].clone(), index, tries: 0, covered: false }).collect();
        ctx.request_repaint();
        Self { covers, count: screens.len(), opened: Instant::now() }
    }

    /// Whether every window is over its screen.
    pub fn is_ready(&self) -> bool {
        self.covers.iter().all(|c| c.covered)
    }

    /// Shows the windows for this frame. Drop it once it tells why it stops.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Stop> {
        let elapsed = self.opened.elapsed();
        let mut stop = None;
        for cover in &mut self.covers {
            // The window system may number the screens in another order (see `Projection::show`).
            if !cover.covered {
                cover.tries = (elapsed.as_millis() / PLACING.as_millis()) as usize;
            }
            let scale = ctx.native_pixels_per_point().unwrap_or(1.0);
            let screen = &cover.screen;
            let mut builder = crate::icon::apply(ViewportBuilder::default())
                .with_title(t!("calibration_warp.series.black_window"))
                .with_decorations(false)
                .with_window_level(WindowLevel::AlwaysOnTop)
                .with_monitor((cover.index + cover.tries) % self.count.max(1));
            if screen.width > 0 {
                builder = builder
                    .with_position(pos2(screen.x as f32, screen.y as f32) / scale)
                    .with_inner_size(vec2(screen.width as f32, screen.height as f32) / scale);
            }
            ctx.show_viewport_immediate(ViewportId::from_hash_of(("projekt-calibration-black", cover.index)), builder, |ui, _class| {
                let area = ui.ctx().viewport_rect();
                let scale = ui.ctx().pixels_per_point();
                let (asked, monitor, outer) = ui.ctx().input_mut(|i| {
                    let asked = i.viewport().close_requested() || i.consume_key(Modifiers::NONE, Key::Escape);
                    (asked, i.viewport().monitor_size, i.viewport().outer_rect)
                });
                if asked {
                    stop = Some(Stop::Asked);
                }
                cover.covered = covers(screen, (area.size() * scale).round(), outer.map(|r| r.min.to_vec2() * scale), monitor.map(|m| m * scale));
                ui.ctx().set_cursor_icon(egui::CursorIcon::None);
                ui.painter().rect_filled(area, 0.0, Color32::BLACK);
            });
        }
        if stop.is_none() && !self.is_ready() && elapsed > OPENING {
            stop = Some(Stop::NotFullscreen);
        }
        ctx.request_repaint();
        stop
    }
}
