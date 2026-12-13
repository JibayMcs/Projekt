//! Placement of the widgets of a panel on its grid: cells, spans, collisions, move and resize.
//! Pure functions, no drawing.

use projekt_graph::{Widget, WidgetId, WidgetKind};

/// True if the two rectangles of cells (`cell` top left, `span` size) share a cell.
pub fn overlaps(a_cell: [u32; 2], a_span: [u32; 2], b_cell: [u32; 2], b_span: [u32; 2]) -> bool {
    (0..2).all(|i| a_cell[i] < b_cell[i] + b_span[i] && b_cell[i] < a_cell[i] + a_span[i])
}

/// True if a rectangle of cells collides with a widget other than `skip`.
pub fn collides(widgets: &[Widget], skip: Option<WidgetId>, cell: [u32; 2], span: [u32; 2]) -> bool {
    widgets.iter().filter(|w| Some(w.id) != skip).any(|w| overlaps(cell, span, w.cell, w.span))
}

/// True if the rectangle fits in a grid of `columns` columns (rows are unbounded).
pub fn fits(cell: [u32; 2], span: [u32; 2], columns: u32) -> bool {
    span[0] >= 1 && span[1] >= 1 && cell[0] + span[0] <= columns
}

/// Whether `widget` may take the rectangle (`cell`, `span`): inside the columns and free.
pub fn can_place(widgets: &[Widget], skip: Option<WidgetId>, cell: [u32; 2], span: [u32; 2], columns: u32) -> bool {
    fits(cell, span, columns) && !collides(widgets, skip, cell, span)
}

/// First free place for a rectangle of `span` cells, scanning row by row, left to right.
/// `None` only when the span is wider than the grid.
pub fn first_free(widgets: &[Widget], span: [u32; 2], columns: u32) -> Option<[u32; 2]> {
    if span[0] == 0 || span[1] == 0 || span[0] > columns {
        return None;
    }
    let rows = rows_used(widgets) + 1;
    for y in 0..=rows {
        for x in 0..=(columns - span[0]) {
            if !collides(widgets, None, [x, y], span) {
                return Some([x, y]);
            }
        }
    }
    None
}

/// Number of rows the widgets reach (0 for an empty panel).
pub fn rows_used(widgets: &[Widget]) -> u32 {
    widgets.iter().map(|w| w.cell[1] + w.span[1]).max().unwrap_or(0)
}

/// Default size of a new widget of this kind, in cells, reduced to fit `columns`.
pub fn default_span(kind: WidgetKind, columns: u32) -> [u32; 2] {
    let span = match kind {
        WidgetKind::Fader => [1, 3],
        WidgetKind::FaderHorizontal => [3, 1],
        WidgetKind::Knob => [2, 2],
        WidgetKind::Xy => [3, 3],
        WidgetKind::Button | WidgetKind::Toggle | WidgetKind::PresetPad | WidgetKind::CueGo | WidgetKind::CueBack => [2, 1],
        WidgetKind::Label => [2, 1],
    };
    [span[0].min(columns.max(1)), span[1]]
}

/// Cell under a point of the grid, `offset` being the position from the top left corner of the
/// grid and `pitch` the size of a cell with its gap (both in the same unit).
pub fn cell_at(offset: [f32; 2], pitch: [f32; 2]) -> [u32; 2] {
    let c = |o: f32, p: f32| if p > 0.0 && o > 0.0 { (o / p).floor() as u32 } else { 0 };
    [c(offset[0], pitch[0]), c(offset[1], pitch[1])]
}

/// Number of whole cells a movement of `pixels` covers (rounded to the nearest, signed).
pub fn cells_moved(pixels: [f32; 2], pitch: [f32; 2]) -> [i32; 2] {
    let c = |d: f32, p: f32| if p > 0.0 { (d / p).round() as i32 } else { 0 };
    [c(pixels[0], pitch[0]), c(pixels[1], pitch[1])]
}

/// Cell of a widget moved by `delta` cells: kept inside the columns and the top of the grid.
pub fn moved_cell(cell: [u32; 2], delta: [i32; 2], span: [u32; 2], columns: u32) -> [u32; 2] {
    let max_x = columns.saturating_sub(span[0]) as i64;
    let x = (i64::from(cell[0]) + i64::from(delta[0])).clamp(0, max_x);
    let y = (i64::from(cell[1]) + i64::from(delta[1])).clamp(0, i64::from(projekt_graph::Panel::CELLS_MAX - span[1].min(projekt_graph::Panel::CELLS_MAX)));
    [x as u32, y as u32]
}

/// Span of a widget resized by `delta` cells (its corner stays): at least one cell, inside the
/// columns.
pub fn resized_span(cell: [u32; 2], span: [u32; 2], delta: [i32; 2], columns: u32) -> [u32; 2] {
    let max_x = i64::from(columns.saturating_sub(cell[0]).max(1));
    let max_y = i64::from(projekt_graph::Panel::CELLS_MAX.saturating_sub(cell[1]).max(1));
    let w = (i64::from(span[0]) + i64::from(delta[0])).clamp(1, max_x);
    let h = (i64::from(span[1]) + i64::from(delta[1])).clamp(1, max_y);
    [w as u32, h as u32]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(id: u64, cell: [u32; 2], span: [u32; 2]) -> Widget {
        let mut w = Widget::new(WidgetKind::Fader, cell);
        w.id = WidgetId(id);
        w.span = span;
        w
    }

    #[test]
    fn overlap_needs_a_shared_cell() {
        assert!(overlaps([0, 0], [2, 2], [1, 1], [1, 1]));
        assert!(overlaps([0, 0], [2, 2], [0, 0], [2, 2]));
        // Touching edges share no cell.
        assert!(!overlaps([0, 0], [2, 2], [2, 0], [1, 1]));
        assert!(!overlaps([0, 0], [2, 2], [0, 2], [1, 1]));
        assert!(!overlaps([3, 3], [1, 1], [0, 0], [3, 3]));
    }

    #[test]
    fn a_widget_does_not_collide_with_itself() {
        let ws = [at(1, [0, 0], [2, 2]), at(2, [2, 0], [1, 1])];
        assert!(collides(&ws, None, [0, 0], [1, 1]));
        assert!(!collides(&ws, Some(WidgetId(1)), [0, 0], [1, 1]));
        assert!(collides(&ws, Some(WidgetId(1)), [2, 0], [1, 1]));
        assert!(!collides(&ws, Some(WidgetId(1)), [0, 1], [2, 2]));
    }

    #[test]
    fn placement_stays_inside_the_columns() {
        let ws = [at(1, [0, 0], [2, 1])];
        assert!(can_place(&ws, None, [2, 0], [2, 1], 4));
        assert!(!can_place(&ws, None, [3, 0], [2, 1], 4), "outside the columns");
        assert!(!can_place(&ws, None, [1, 0], [1, 1], 4), "on a widget");
        assert!(!can_place(&ws, None, [0, 5], [0, 1], 4), "empty span");
    }

    #[test]
    fn first_free_scans_row_by_row() {
        let mut ws = vec![];
        assert_eq!(first_free(&ws, [2, 1], 4), Some([0, 0]));
        ws.push(at(1, [0, 0], [2, 1]));
        assert_eq!(first_free(&ws, [2, 1], 4), Some([2, 0]));
        ws.push(at(2, [2, 0], [2, 1]));
        assert_eq!(first_free(&ws, [2, 1], 4), Some([0, 1]));
        // A tall widget leaves a hole beside it that a small one fills.
        let ws = [at(1, [0, 0], [1, 3])];
        assert_eq!(first_free(&ws, [1, 1], 2), Some([1, 0]));
        assert_eq!(first_free(&ws, [2, 1], 2), Some([0, 3]));
        assert_eq!(first_free(&ws, [5, 1], 4), None, "wider than the grid");
    }

    #[test]
    fn rows_used_and_default_spans() {
        assert_eq!(rows_used(&[]), 0);
        assert_eq!(rows_used(&[at(1, [0, 2], [1, 3])]), 5);
        assert_eq!(default_span(WidgetKind::FaderHorizontal, 2), [2, 1], "reduced to the columns");
        assert_eq!(default_span(WidgetKind::Xy, 8), [3, 3]);
        assert_eq!(default_span(WidgetKind::Knob, 0), [1, 2], "never zero wide");
    }

    #[test]
    fn pixels_to_cells() {
        assert_eq!(cell_at([0.0, 0.0], [50.0, 50.0]), [0, 0]);
        assert_eq!(cell_at([49.9, 100.0], [50.0, 50.0]), [0, 2]);
        assert_eq!(cell_at([-10.0, 75.0], [50.0, 50.0]), [0, 1], "left of the grid is column 0");
        assert_eq!(cell_at([10.0, 10.0], [0.0, 0.0]), [0, 0]);
        assert_eq!(cells_moved([26.0, -26.0], [50.0, 50.0]), [1, -1]);
        assert_eq!(cells_moved([24.0, 0.0], [50.0, 50.0]), [0, 0]);
    }

    #[test]
    fn moving_is_clamped_to_the_grid() {
        assert_eq!(moved_cell([1, 1], [1, 2], [2, 1], 4), [2, 3]);
        assert_eq!(moved_cell([1, 1], [5, 0], [2, 1], 4), [2, 1], "right edge");
        assert_eq!(moved_cell([1, 1], [-5, -5], [2, 1], 4), [0, 0], "top left corner");
        assert_eq!(moved_cell([0, 0], [0, 0], [6, 1], 4), [0, 0], "wider than the grid");
    }

    #[test]
    fn resizing_keeps_at_least_one_cell() {
        assert_eq!(resized_span([0, 0], [2, 2], [1, 1], 4), [3, 3]);
        assert_eq!(resized_span([0, 0], [2, 2], [-5, -5], 4), [1, 1]);
        assert_eq!(resized_span([2, 0], [1, 1], [9, 0], 4), [2, 1], "stops at the last column");
        assert_eq!(resized_span([3, 0], [1, 1], [-1, 0], 4), [1, 1]);
    }
}
