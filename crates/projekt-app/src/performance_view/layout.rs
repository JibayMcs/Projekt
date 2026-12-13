//! Pure layout of the performance view: a preview column on the left, the control panels on the
//! rest of the width.
//!
//! The preview comes first on the left because the panels of a live set are wide grids (pads,
//! faders) that need the width, while a 16:9 preview stays readable in a third of it: on 1920x1080
//! it is about 576 x 324 points, on 1600x900 about 480 x 270, and the panels keep two thirds of
//! the width and the whole height. The column can be dragged wider or collapsed to give the panels
//! everything.

use egui::{Rect, pos2, vec2};

/// Default share of the width taken by the preview column.
pub const PREVIEW_DEFAULT: f32 = 0.3;
/// Limits of that share.
pub const PREVIEW_MIN: f32 = 0.15;
pub const PREVIEW_MAX: f32 = 0.6;
/// Narrowest preview column (points): below it the preview is unreadable.
const PREVIEW_MIN_WIDTH: f32 = 240.0;

/// A stored or dragged share brought back into its limits (NaN gives the default).
pub fn clamp_fraction(f: f32) -> f32 {
    if f.is_finite() { f.clamp(PREVIEW_MIN, PREVIEW_MAX) } else { PREVIEW_DEFAULT }
}

/// The areas of the view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Regions {
    /// Preview column; `None` when collapsed.
    pub preview: Option<Rect>,
    /// Drag handle between the preview and the panels; `None` when collapsed.
    pub handle: Option<Rect>,
    /// Control panels.
    pub panels: Rect,
}

/// Splits `area`: the preview column on the left (when `open`) of `fraction` of the width (at
/// least [`PREVIEW_MIN_WIDTH`] when the area allows it, never more than [`PREVIEW_MAX`]), a handle
/// of width `gap`, then the panels on the rest.
pub fn split(area: Rect, gap: f32, open: bool, fraction: f32) -> Regions {
    if !open {
        return Regions { preview: None, handle: None, panels: area };
    }
    let max = (area.width() * PREVIEW_MAX).max(0.0);
    let width = (area.width() * clamp_fraction(fraction)).max(PREVIEW_MIN_WIDTH.min(max)).min(max);
    let preview = Rect::from_min_size(area.min, vec2(width, area.height()));
    let handle = Rect::from_min_size(pos2(preview.max.x, area.min.y), vec2(gap, area.height()));
    let panels = Rect::from_min_max(pos2((handle.max.x).min(area.max.x), area.min.y), area.max);
    Regions { preview: Some(preview), handle: Some(handle), panels }
}

/// Share of `area` that puts the handle's left edge at `x` (while dragging), within the limits.
pub fn fraction_for(area: Rect, x: f32) -> f32 {
    clamp_fraction((x - area.min.x) / area.width().max(1.0))
}

/// The biggest rectangle of aspect `ratio` (width / height) centred in `area`.
pub fn fit_rect(area: Rect, ratio: f32) -> Rect {
    let ratio = if ratio.is_finite() && ratio > 0.0 { ratio } else { 16.0 / 9.0 };
    let (w, h) = if area.width() / area.height().max(1.0) > ratio { (area.height() * ratio, area.height()) } else { (area.width(), area.width() / ratio) };
    Rect::from_center_size(area.center(), vec2(w, h))
}

/// Like [`fit_rect`] but stuck to the top of `area` (the preview column starts under the bar).
pub fn fit_top(area: Rect, ratio: f32) -> Rect {
    let fit = fit_rect(area, ratio);
    Rect::from_min_size(pos2(fit.min.x, area.min.y), fit.size())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(10.0, 20.0), vec2(w, h))
    }

    #[test]
    fn the_regions_tile_the_area_without_overlap() {
        let a = area(1920.0, 1000.0);
        let r = split(a, 8.0, true, PREVIEW_DEFAULT);
        let (preview, handle) = (r.preview.unwrap(), r.handle.unwrap());
        assert_eq!(preview.min, a.min);
        assert_eq!(handle.min.x, preview.max.x);
        assert_eq!(r.panels.min.x, handle.max.x);
        assert_eq!(r.panels.max, a.max);
        assert!(r.panels.width() > 2.0 * preview.width() - 1.0, "the panels keep about two thirds");
    }

    #[test]
    fn the_preview_stays_16_9_readable_on_common_screens() {
        for (w, h) in [(1920.0, 1000.0), (1600.0, 840.0)] {
            let r = split(area(w, h), 8.0, true, PREVIEW_DEFAULT);
            let p = fit_top(r.preview.unwrap(), 16.0 / 9.0);
            assert!(p.width() >= 400.0 && p.height() >= 225.0, "{w}x{h}: {p:?}");
            assert!(r.panels.width() >= 1000.0, "the panels keep the width");
        }
    }

    #[test]
    fn a_collapsed_preview_gives_everything_to_the_panels() {
        let a = area(1200.0, 700.0);
        let r = split(a, 8.0, false, 0.3);
        assert_eq!((r.preview, r.handle, r.panels), (None, None, a));
    }

    #[test]
    fn the_share_is_kept_within_its_limits() {
        assert_eq!(clamp_fraction(f32::NAN), PREVIEW_DEFAULT);
        assert_eq!(clamp_fraction(0.0), PREVIEW_MIN);
        assert_eq!(clamp_fraction(0.99), PREVIEW_MAX);
        let a = area(1000.0, 500.0);
        assert!((fraction_for(a, a.min.x + 400.0) - 0.4).abs() < 1e-6);
        assert_eq!(fraction_for(a, a.min.x - 50.0), PREVIEW_MIN);
        let wide = split(a, 8.0, true, 0.9).preview.unwrap();
        assert!(wide.width() <= 600.0 + 0.01);
    }

    #[test]
    fn a_tiny_area_does_not_produce_negative_sizes() {
        let r = split(area(200.0, 40.0), 8.0, true, 0.3);
        for rect in [r.preview.unwrap(), r.handle.unwrap(), r.panels] {
            assert!(rect.width() >= 0.0 && rect.height() >= 0.0);
        }
    }

    #[test]
    fn the_preview_keeps_its_aspect_ratio_centred() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 300.0));
        let r = fit_rect(area, 16.0 / 9.0);
        assert!((r.width() / r.height() - 16.0 / 9.0).abs() < 0.01);
        assert_eq!(r.height(), 300.0);
        assert_eq!(r.center(), area.center());
        let tall = fit_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 800.0)), 2.0);
        assert_eq!(tall.width(), 300.0);
        assert_eq!(fit_rect(area, f32::NAN).height(), 300.0, "a bad ratio falls back to 16:9");
        let top = fit_top(Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 800.0)), 2.0);
        assert_eq!((top.min.y, top.width(), top.height()), (0.0, 300.0, 150.0));
    }
}
