//! On-screen navigation gizmo of the framing view, for those who do not use the shortcuts: a
//! ball of the world axes (drag to orbit, click an axis to look along it, as in Blender) and four
//! buttons to drag: look around from the camera (pan and tilt), move in the plane of the screen,
//! zoom, roll. Drawn over the top right corner of the view.

use egui::{Align2, Color32, CursorIcon, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, vec2};
use projekt_graph::camera::CameraSettings;

use super::camera::{self, ELEVATION_LIMIT, Vec3};
use crate::theme;

/// Radius of the axes ball (points).
const BALL_RADIUS: f32 = theme::GIZMO_BALL / 2.0;
/// Side of a button (points).
const BUTTON: f32 = theme::GIZMO_BUTTON;
/// Gap between the ball and the buttons, and between two buttons.
const GAP: f32 = theme::SPACE_S;
/// Margin from the corner of the view.
const MARGIN: f32 = theme::SPACE_M;
/// Radius of the end of an axis (points): the click target.
const AXIS_END: f32 = theme::SPACE_M + theme::STROKE;
/// Degrees per point of the ball and of the look button.
const DEGREES_PER_POINT: f32 = 0.4;
/// Degrees of roll per point of the roll button.
const ROLL_PER_POINT: f32 = 0.3;
/// Points of vertical drag per zoom notch.
const POINTS_PER_NOTCH: f32 = 40.0;

/// Rectangle of the gizmo in `view`: the ball, then the four buttons in a 2 x 2 grid.
pub fn rect(view: Rect) -> Rect {
    let width = (2.0 * BALL_RADIUS).max(2.0 * BUTTON + GAP);
    let height = 2.0 * BALL_RADIUS + GAP + 2.0 * BUTTON + GAP;
    Rect::from_min_size(pos2(view.max.x - MARGIN - width, view.min.y + MARGIN), vec2(width, height))
}

/// What the gizmo did on a frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct Outcome {
    /// New settings, if a part was dragged or an axis clicked.
    pub settings: Option<CameraSettings>,
    /// A part is being dragged: the writes belong to the current gesture.
    pub active: bool,
}

/// The six axis ends: direction, label, colour, and the view seen from that side (azimuth,
/// elevation) when clicked.
const AXES: [(Vec3, &str, Color32, f32, f32); 6] = [
    ([1.0, 0.0, 0.0], "X", Color32::from_rgb(230, 70, 80), 90.0, 0.0),
    ([-1.0, 0.0, 0.0], "-X", Color32::from_rgb(230, 70, 80), -90.0, 0.0),
    ([0.0, 1.0, 0.0], "Y", Color32::from_rgb(120, 200, 70), 0.0, ELEVATION_LIMIT),
    ([0.0, -1.0, 0.0], "-Y", Color32::from_rgb(120, 200, 70), 0.0, -ELEVATION_LIMIT),
    ([0.0, 0.0, 1.0], "Z", Color32::from_rgb(70, 140, 240), 0.0, 0.0),
    ([0.0, 0.0, -1.0], "-Z", Color32::from_rgb(70, 140, 240), 180.0, 0.0),
];

fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Ends of the axes on the ball: (index in [`AXES`], position, depth), drawn far first (depth
/// > 0: the axis points away from the viewer).
pub fn axis_ends(s: &CameraSettings, centre: Pos2) -> Vec<(usize, Pos2, f32)> {
    let (forward, right, up) = camera::basis(s);
    let mut ends: Vec<(usize, Pos2, f32)> = AXES
        .iter()
        .enumerate()
        .map(|(k, (a, ..))| (k, centre + vec2(dot(*a, right), -dot(*a, up)) * (BALL_RADIUS - AXIS_END), dot(*a, forward)))
        .collect();
    ends.sort_by(|a, b| b.2.total_cmp(&a.2));
    ends
}

/// The view seen from the side of the axis `k`: same target and distance.
pub fn along_axis(s: &CameraSettings, k: usize) -> CameraSettings {
    let (_, _, _, azimuth, elevation) = AXES[k];
    CameraSettings { azimuth, elevation, ..*s }
}

fn grab_cursor(ui: &Ui, r: &Response) {
    if r.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    } else if r.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
}

/// Draws the gizmo in `area` (see [`rect`]) for the settings `s` and applies its drags.
/// `view_height`: height of the view in points (speed of the move button).
pub fn show(ui: &mut Ui, area: Rect, s: &CameraSettings, view_height: f32) -> Outcome {
    let mut out = Outcome::default();
    let mut current = *s;
    let painter = ui.painter_at(area.expand(theme::STROKE_STRONG));
    let fill = Color32::from_black_alpha(130);
    let stroke = Stroke::new(theme::STROKE, Color32::from_white_alpha(60));

    // Ball: drag to orbit, click an axis end to look along it.
    let centre = pos2(area.center().x, area.min.y + BALL_RADIUS);
    let ball_rect = Rect::from_center_size(centre, Vec2::splat(2.0 * BALL_RADIUS));
    let ball = ui.interact(ball_rect, ui.scope_id().with("framing_gizmo_ball"), Sense::click_and_drag());
    let hover = ball.hover_pos().filter(|p| p.distance(centre) <= BALL_RADIUS);
    let ball_fill = if hover.is_some() || ball.dragged() { Color32::from_black_alpha(170) } else { fill };
    painter.circle(centre, BALL_RADIUS, ball_fill, stroke);
    let ends = axis_ends(&current, centre);
    let hovered_axis = hover.and_then(|p| ends.iter().rev().find(|(_, e, _)| e.distance(p) <= AXIS_END).map(|(k, ..)| *k));
    for &(k, end, depth) in &ends {
        let (_, label, colour, ..) = AXES[k];
        let colour = if depth > 0.0 { colour.gamma_multiply(0.55) } else { colour };
        let positive = !label.starts_with('-');
        if positive {
            painter.line_segment([centre, end], Stroke::new(theme::STROKE_STRONG, colour));
        }
        let radius = if hovered_axis == Some(k) {
            AXIS_END + theme::STROKE_STRONG
        } else if positive {
            AXIS_END
        } else {
            AXIS_END - theme::STROKE_STRONG - theme::STROKE
        };
        if positive {
            painter.circle_filled(end, radius, colour);
            painter.text(end, Align2::CENTER_CENTER, label, FontId::proportional(theme::TEXT_MIN), Color32::BLACK);
        } else {
            painter.circle(end, radius, colour.gamma_multiply(0.35), Stroke::new(theme::STROKE_ACCENT, colour));
        }
    }
    let ball = ball.on_hover_text(projekt_i18n::t!("framing.gizmo.orbit"));
    grab_cursor(ui, &ball);
    if ball.dragged() {
        let d = ball.drag_delta();
        if d != Vec2::ZERO {
            current = camera::orbit(&current, d.x, d.y, DEGREES_PER_POINT);
            out.settings = Some(current);
        }
        out.active = true;
    } else if ball.clicked()
        && let Some(k) = hovered_axis
    {
        current = along_axis(&current, k);
        out.settings = Some(current);
    }

    // Buttons, each dragged.
    type Apply = fn(&CameraSettings, Vec2, f32) -> CameraSettings;
    let buttons: [(&str, String, Apply); 4] = [
        (egui_phosphor::regular::EYE, projekt_i18n::t!("framing.gizmo.look"), |s, d, _| camera::look(s, d.x, d.y, DEGREES_PER_POINT)),
        (egui_phosphor::regular::HAND, projekt_i18n::t!("framing.gizmo.pan"), |s, d, h| camera::pan(s, d.x, d.y, h)),
        (egui_phosphor::regular::MAGNIFYING_GLASS, projekt_i18n::t!("framing.gizmo.zoom"), |s, d, _| camera::zoom(s, -d.y / POINTS_PER_NOTCH)),
        (egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE, projekt_i18n::t!("framing.gizmo.roll"), |s, d, _| camera::roll(s, -d.x * ROLL_PER_POINT)),
    ];
    let top = area.min.y + 2.0 * BALL_RADIUS + GAP;
    for (k, (icon, tip, apply)) in buttons.into_iter().enumerate() {
        let (col, row) = ((k % 2) as f32, (k / 2) as f32);
        let left = area.min.x + (area.width() - 2.0 * BUTTON - GAP) / 2.0;
        let r = Rect::from_min_size(pos2(left + col * (BUTTON + GAP), top + row * (BUTTON + GAP)), Vec2::splat(BUTTON));
        let response = ui.interact(r, ui.scope_id().with(("framing_gizmo_button", k)), Sense::drag());
        let highlighted = response.hovered() || response.dragged();
        painter.rect(r, theme::RADIUS_LARGE, if highlighted { Color32::from_black_alpha(190) } else { fill }, stroke, egui::StrokeKind::Inside);
        painter.text(r.center(), Align2::CENTER_CENTER, icon, FontId::proportional(theme::GIZMO_ICON), if highlighted { Color32::WHITE } else { Color32::from_white_alpha(200) });
        let response = response.on_hover_text(tip);
        grab_cursor(ui, &response);
        if response.dragged() {
            let d = response.drag_delta();
            if d != Vec2::ZERO {
                current = apply(&current, d, view_height);
                out.settings = Some(current);
            }
            out.active = true;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gizmo_fits_in_the_top_right_corner() {
        let view = Rect::from_min_size(pos2(10.0, 20.0), vec2(700.0, 400.0));
        let r = rect(view);
        assert!(view.contains_rect(r));
        assert!((view.max.x - r.max.x - MARGIN).abs() < 1e-3 && (r.min.y - view.min.y - MARGIN).abs() < 1e-3);
    }

    #[test]
    fn axes_follow_the_camera() {
        // Seen from +Z (azimuth 0, elevation 0): X to the right, Y up, Z towards the viewer.
        let s = CameraSettings { azimuth: 0.0, elevation: 0.0, ..CameraSettings::default() };
        let c = pos2(100.0, 100.0);
        let ends = axis_ends(&s, c);
        let end = |label: &str| ends.iter().find(|(k, ..)| AXES[*k].1 == label).unwrap();
        assert!(end("X").1.x > c.x + 10.0 && (end("X").1.y - c.y).abs() < 1e-3);
        assert!(end("Y").1.y < c.y - 10.0);
        assert!(end("Z").2 < 0.0, "Z points to the viewer");
        assert!(end("-Z").2 > 0.0);
        // Drawn far first.
        assert!(ends.windows(2).all(|w| w[0].2 >= w[1].2));
    }

    #[test]
    fn clicking_an_axis_looks_along_it() {
        let s = CameraSettings { azimuth: 33.0, elevation: 12.0, distance: 4.0, target_x: 1.0, ..CameraSettings::default() };
        let x = AXES.iter().position(|a| a.1 == "X").unwrap();
        let v = along_axis(&s, x);
        // The camera is on the +X side of the target.
        let p = camera::position(&v);
        assert!((p[0] - (1.0 + 4.0)).abs() < 1e-3 && p[2].abs() < 1e-3, "{p:?}");
        assert_eq!((v.distance, v.target_x), (s.distance, s.target_x));
        let top = along_axis(&s, AXES.iter().position(|a| a.1 == "Y").unwrap());
        assert_eq!(top.elevation, ELEVATION_LIMIT);
    }
}
