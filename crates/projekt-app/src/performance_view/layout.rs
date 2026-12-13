//! Pure layout of the performance view: where the blocks go and how big the preset pads are.

use egui::{Rect, pos2, vec2};

/// Smallest and largest side of a pad (points). Below the smallest the grid scrolls.
pub const PAD_MIN: f32 = 44.0;
pub const PAD_MAX: f32 = 150.0;

/// Grid of pads: `columns` x `rows` square cells of side `cell`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PadGrid {
    pub columns: usize,
    pub rows: usize,
    pub cell: f32,
}

/// Side of the square cells when `count` pads are laid out in `columns` columns inside `width` x `height`.
fn fit(count: usize, columns: usize, width: f32, height: f32, gap: f32) -> f32 {
    let rows = count.div_ceil(columns);
    let by_width = (width - gap * (columns - 1) as f32) / columns as f32;
    let by_height = (height - gap * (rows - 1) as f32) / rows as f32;
    by_width.min(by_height)
}

/// Grid of `count` pads in the room `width` x `height`: the column count that gives the biggest
/// cells (the fewest columns on a tie), the cell clamped to [`PAD_MIN`]..=[`PAD_MAX`]. With too
/// little room the cells stay at the minimum and the caller scrolls the rows.
pub fn pad_grid(count: usize, width: f32, height: f32, gap: f32) -> PadGrid {
    if count == 0 {
        return PadGrid { columns: 0, rows: 0, cell: 0.0 };
    }
    let (mut best, mut best_cell) = (1, f32::MIN);
    for columns in 1..=count {
        let cell = fit(count, columns, width, height, gap);
        if cell > best_cell + 0.01 {
            (best, best_cell) = (columns, cell);
        }
    }
    PadGrid { columns: best, rows: count.div_ceil(best), cell: best_cell.clamp(PAD_MIN, PAD_MAX) }
}

/// The blocks of the view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Regions {
    /// Large preview of the chosen output.
    pub preview: Rect,
    /// Grid of preset pads.
    pub pads: Rect,
    /// Right column: cues, Master, control panels.
    pub side: Rect,
}

/// Width of the right column for a view `width` wide.
pub fn side_width(width: f32) -> f32 {
    (width * 0.32).clamp(280.0, 440.0).min(width * 0.5)
}

/// Splits `area`: the right column, then the preview over the pads on the left.
pub fn regions(area: Rect, gap: f32) -> Regions {
    let side_w = side_width(area.width());
    let main_w = (area.width() - side_w - gap).max(0.0);
    let main = Rect::from_min_size(area.min, vec2(main_w, area.height()));
    let side = Rect::from_min_max(pos2(main.max.x + gap, area.min.y), area.max);
    let preview_h = ((main.height() - gap) * 0.58).max(0.0);
    let preview = Rect::from_min_size(main.min, vec2(main.width(), preview_h));
    let pads = Rect::from_min_max(pos2(main.min.x, preview.max.y + gap), main.max);
    Regions { preview, pads, side }
}

/// The biggest rectangle of aspect `ratio` (width / height) centred in `area`.
pub fn fit_rect(area: Rect, ratio: f32) -> Rect {
    let ratio = if ratio.is_finite() && ratio > 0.0 { ratio } else { 16.0 / 9.0 };
    let (w, h) = if area.width() / area.height().max(1.0) > ratio { (area.height() * ratio, area.height()) } else { (area.width(), area.width() / ratio) };
    Rect::from_center_size(area.center(), vec2(w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_pad_no_grid() {
        assert_eq!(pad_grid(0, 500.0, 300.0, 6.0).columns, 0);
    }

    #[test]
    fn a_single_pad_takes_the_room_up_to_the_maximum() {
        let g = pad_grid(1, 400.0, 300.0, 6.0);
        assert_eq!((g.columns, g.rows), (1, 1));
        assert_eq!(g.cell, PAD_MAX);
        assert_eq!(pad_grid(1, 100.0, 90.0, 6.0).cell, 90.0);
    }

    #[test]
    fn nine_pads_in_a_square_make_three_by_three() {
        let g = pad_grid(9, 330.0, 330.0, 6.0);
        assert_eq!((g.columns, g.rows), (3, 3));
        assert!(g.cell <= (330.0 - 12.0) / 3.0 + 0.01);
    }

    #[test]
    fn a_wide_low_room_makes_a_single_row() {
        let g = pad_grid(8, 800.0, 90.0, 6.0);
        assert_eq!((g.columns, g.rows), (8, 1));
    }

    #[test]
    fn a_tall_narrow_room_makes_a_single_column() {
        let g = pad_grid(4, 70.0, 600.0, 6.0);
        assert_eq!((g.columns, g.rows), (1, 4));
    }

    #[test]
    fn the_grid_always_holds_every_pad_and_never_shrinks_below_the_minimum() {
        for count in [1, 2, 5, 16, 64, 200] {
            let g = pad_grid(count, 300.0, 120.0, 6.0);
            assert!(g.columns * g.rows >= count, "{count} pads");
            assert!(g.cell >= PAD_MIN && g.cell <= PAD_MAX);
        }
        // Far too many for the room: minimum cell, the caller scrolls.
        assert_eq!(pad_grid(200, 300.0, 120.0, 6.0).cell, PAD_MIN);
    }

    #[test]
    fn the_regions_tile_the_area_without_overlap() {
        let area = Rect::from_min_size(pos2(10.0, 20.0), vec2(1200.0, 700.0));
        let r = regions(area, 8.0);
        assert!(r.side.min.x >= r.preview.max.x + 8.0 - 0.01);
        assert!(r.pads.min.y >= r.preview.max.y + 8.0 - 0.01);
        assert_eq!(r.preview.min, area.min);
        assert_eq!(r.side.max, area.max);
        assert_eq!(r.pads.max.y, area.max.y);
        assert!(r.preview.height() > r.pads.height(), "the preview is the big block");
        assert!((280.0..=440.0).contains(&r.side.width()));
    }

    #[test]
    fn a_tiny_area_does_not_produce_negative_sizes() {
        let r = regions(Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 40.0)), 8.0);
        for rect in [r.preview, r.pads, r.side] {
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
    }
}
