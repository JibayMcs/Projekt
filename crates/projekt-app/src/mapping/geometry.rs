//! Pure geometry of the mapping mode: conversions between the screen and the normalized frame
//! of the displayed image, hit tests and selection. No egui state, so it is unit tested.

use std::collections::BTreeSet;

use egui::{Pos2, Rect, pos2};

/// Pick distance of a handle (screen points): twice its drawn radius.
pub const HANDLE_RADIUS: f32 = 2.0 * crate::theme::HANDLE_RADIUS;
/// Pick distance of a line (screen points).
pub const LINE_TOLERANCE: f32 = crate::theme::SPACE_S;

/// Screen position of a point of the normalized frame (0,0 top left of the image, 1,1 bottom
/// right). `image` is the rectangle the image really covers (letterboxing excluded).
pub fn to_screen(image: Rect, p: [f32; 2]) -> Pos2 {
    pos2(image.min.x + p[0] * image.width(), image.min.y + p[1] * image.height())
}

/// Point of the normalized frame under a screen position (may be outside 0..1: the letterbox).
pub fn to_normalized(image: Rect, p: Pos2) -> [f32; 2] {
    if image.width() <= 0.0 || image.height() <= 0.0 {
        return [0.0, 0.0];
    }
    [(p.x - image.min.x) / image.width(), (p.y - image.min.y) / image.height()]
}

/// Index of the point nearest to `p` within `radius`.
pub fn nearest(points: &[Pos2], p: Pos2, radius: f32) -> Option<usize> {
    points
        .iter()
        .enumerate()
        .map(|(i, q)| (i, q.distance(p)))
        .filter(|(_, d)| *d <= radius)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Indices of the points inside a rectangle (the selection rectangle).
pub fn inside(points: &[Pos2], rect: Rect) -> Vec<usize> {
    points.iter().enumerate().filter(|(_, q)| rect.contains(**q)).map(|(i, _)| i).collect()
}

/// Closest point of the segment `a`-`b` to `p`, with its parameter along the segment (0..1).
pub fn project_on_segment(a: Pos2, b: Pos2, p: Pos2) -> (Pos2, f32) {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 <= f32::EPSILON {
        return (a, 0.0);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    (a + ab * t, t)
}

/// Nearest segment (index in `segments`) within `tolerance` of `p`, and the parameter of the
/// projection along it.
pub fn nearest_segment(points: &[Pos2], segments: &[(usize, usize)], p: Pos2, tolerance: f32) -> Option<(usize, f32)> {
    segments
        .iter()
        .enumerate()
        .filter_map(|(k, &(a, b))| {
            let (qa, qb) = (*points.get(a)?, *points.get(b)?);
            let (q, t) = project_on_segment(qa, qb, p);
            let d = q.distance(p);
            (d <= tolerance).then_some((k, t, d))
        })
        .min_by(|x, y| x.2.total_cmp(&y.2))
        .map(|(k, t, _)| (k, t))
}

/// Shift+click: adds the point to the selection, or removes it.
pub fn toggle(selection: &mut BTreeSet<usize>, i: usize) {
    if !selection.remove(&i) {
        selection.insert(i);
    }
}

/// Offset, in the normalized frame, of one pixel of an output of `size` (`fine`: ten times less).
pub fn pixel_step(size: (u32, u32), fine: bool) -> [f32; 2] {
    let k = if fine { 0.1 } else { 1.0 };
    [k / size.0.max(1) as f32, k / size.1.max(1) as f32]
}

/// Segments of the calibration pattern (white on black): the frame, a square grid, the
/// diagonals and the center cross. Square cells: nine rows, as many columns as the ratio gives.
pub fn mire_lines(image: Rect) -> Vec<[Pos2; 2]> {
    let mut lines = Vec::new();
    if image.width() <= 0.0 || image.height() <= 0.0 {
        return lines;
    }
    let rows = 9usize;
    let cols = ((image.width() / image.height() * rows as f32).round() as usize).max(1);
    for i in 0..=cols {
        let x = image.min.x + image.width() * i as f32 / cols as f32;
        lines.push([pos2(x, image.min.y), pos2(x, image.max.y)]);
    }
    for j in 0..=rows {
        let y = image.min.y + image.height() * j as f32 / rows as f32;
        lines.push([pos2(image.min.x, y), pos2(image.max.x, y)]);
    }
    lines.push([image.left_top(), image.right_bottom()]);
    lines.push([image.right_top(), image.left_bottom()]);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::adjust;

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5
    }

    #[test]
    fn screen_and_normalized_frame_agree_with_letterboxing() {
        // 16:9 image in a 1000x1000 window: pillarbox bars above and below.
        let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 1000.0));
        let image = adjust(area, 16.0 / 9.0);
        assert!((image.width() - 1000.0).abs() < 1e-3 && (image.height() - 562.5).abs() < 1e-3);
        // The corners of the image are the corners of the normalized frame, not of the window.
        assert!(close(to_normalized(image, image.left_top()), [0.0, 0.0]));
        assert!(close(to_normalized(image, image.right_bottom()), [1.0, 1.0]));
        assert!(close(to_normalized(image, area.center()), [0.5, 0.5]));
        // The bar is outside the frame.
        assert!(to_normalized(image, pos2(500.0, 10.0))[1] < 0.0);
        // Narrow window: bars left and right.
        let tall = adjust(Rect::from_min_max(pos2(100.0, 50.0), pos2(500.0, 450.0)), 2.0);
        assert!(close(to_normalized(tall, to_screen(tall, [0.25, 0.75])), [0.25, 0.75]));
        assert!(close(to_normalized(tall, tall.left_top()), [0.0, 0.0]));
    }

    #[test]
    fn degenerate_image_gives_the_origin() {
        let flat = Rect::from_min_max(pos2(5.0, 5.0), pos2(5.0, 5.0));
        assert_eq!(to_normalized(flat, pos2(9.0, 9.0)), [0.0, 0.0]);
        assert!(mire_lines(flat).is_empty());
    }

    #[test]
    fn nearest_picks_the_closest_within_radius() {
        let pts = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(100.0, 100.0)];
        assert_eq!(nearest(&pts, pos2(8.0, 1.0), 10.0), Some(1));
        assert_eq!(nearest(&pts, pos2(50.0, 50.0), 10.0), None);
        assert_eq!(nearest(&[], pos2(0.0, 0.0), 10.0), None);
    }

    #[test]
    fn rectangle_selects_the_points_inside() {
        let pts = [pos2(0.0, 0.0), pos2(10.0, 10.0), pos2(20.0, 20.0)];
        let r = Rect::from_min_max(pos2(5.0, 5.0), pos2(25.0, 25.0));
        assert_eq!(inside(&pts, r), vec![1, 2]);
    }

    #[test]
    fn nearest_segment_gives_the_projection() {
        let pts = [pos2(0.0, 0.0), pos2(100.0, 0.0), pos2(100.0, 100.0)];
        let segs = [(0, 1), (1, 2)];
        let (k, t) = nearest_segment(&pts, &segs, pos2(25.0, 3.0), 6.0).unwrap();
        assert_eq!(k, 0);
        assert!((t - 0.25).abs() < 1e-5);
        assert!(nearest_segment(&pts, &segs, pos2(25.0, 30.0), 6.0).is_none());
    }

    #[test]
    fn shift_click_toggles() {
        let mut s = BTreeSet::new();
        toggle(&mut s, 2);
        toggle(&mut s, 3);
        toggle(&mut s, 2);
        assert_eq!(s.into_iter().collect::<Vec<_>>(), vec![3]);
    }

    #[test]
    fn one_pixel_step_and_fine_step() {
        let s = pixel_step((1920, 1080), false);
        assert!((s[0] - 1.0 / 1920.0).abs() < 1e-9 && (s[1] - 1.0 / 1080.0).abs() < 1e-9);
        let f = pixel_step((1920, 1080), true);
        assert!((f[0] * 10.0 - s[0]).abs() < 1e-9);
        assert!(pixel_step((0, 0), false)[0].is_finite());
    }

    #[test]
    fn mire_has_square_cells() {
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(1600.0, 900.0));
        // 16 columns + 1, 9 rows + 1, 2 diagonals.
        assert_eq!(mire_lines(r).len(), 17 + 10 + 2);
    }
}
