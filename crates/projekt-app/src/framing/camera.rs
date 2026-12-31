//! Pure camera math of the framing window, on the orbit model of the 3D nodes (see
//! `projekt_engine::render3d::Camera::orbit`): position = target + distance * (cos(el) sin(az),
//! sin(el), cos(el) cos(az)), then a roll around the view axis. Any position and view direction
//! is expressed in it: target = position + forward * distance.
//!
//! Screen conventions: `dx` grows to the right, `dy` grows downwards (egui).

use projekt_graph::camera::CameraSettings;

pub type Vec3 = [f32; 3];

/// Elevation limit of the parameters (degrees).
pub const ELEVATION_LIMIT: f32 = 89.0;
/// Bounds of the distance parameter.
pub const DISTANCE_RANGE: (f32, f32) = (0.1, 100.0);
/// Bounds of the field of view parameter (degrees).
pub const FOV_RANGE: (f32, f32) = (5.0, 120.0);
/// Bounds of the target parameters.
pub const TARGET_LIMIT: f32 = 100.0;
/// Bounds of the lens shift parameters.
pub const SHIFT_LIMIT: f32 = 2.0;

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: Vec3, k: f32) -> Vec3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn length(a: Vec3) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn normalize(a: Vec3) -> Vec3 {
    let l = length(a);
    if l > 1e-12 { scale(a, 1.0 / l) } else { [0.0, 0.0, -1.0] }
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Angle in degrees brought back within -180..=180.
pub fn wrap_degrees(a: f32) -> f32 {
    let v = (a + 180.0).rem_euclid(360.0) - 180.0;
    if v == -180.0 && a > 0.0 { 180.0 } else { v }
}

/// Unit vector from the target to the camera.
pub fn direction(azimuth: f32, elevation: f32) -> Vec3 {
    let (az, el) = (azimuth.to_radians(), elevation.clamp(-ELEVATION_LIMIT, ELEVATION_LIMIT).to_radians());
    [el.cos() * az.sin(), el.sin(), el.cos() * az.cos()]
}

pub fn target(s: &CameraSettings) -> Vec3 {
    [s.target_x, s.target_y, s.target_z]
}

fn set_target(s: &mut CameraSettings, t: Vec3) {
    [s.target_x, s.target_y, s.target_z] = t;
}

/// Position of the camera.
pub fn position(s: &CameraSettings) -> Vec3 {
    add(target(s), scale(direction(s.azimuth, s.elevation), s.distance))
}

/// Unit view direction (from the camera to the target).
pub fn forward(s: &CameraSettings) -> Vec3 {
    scale(direction(s.azimuth, s.elevation), -1.0)
}

/// Axes of the camera as on screen: forward, right and up, roll included (same construction as
/// `Camera::rolled` of the engine).
pub fn basis(s: &CameraSettings) -> (Vec3, Vec3, Vec3) {
    let f = forward(s);
    let right = normalize(cross(f, [0.0, 1.0, 0.0]));
    let up = cross(right, f);
    let (sin, cos) = s.roll.to_radians().sin_cos();
    let up_rolled = add(scale(up, cos), scale(right, sin));
    let right_rolled = add(scale(right, cos), scale(up, -sin));
    (f, right_rolled, up_rolled)
}

/// Settings of a camera at `position` looking along `forward`, its target `distance` ahead. The
/// field of view and the roll come from `base`. A vertical direction is clamped to the
/// elevation limit.
pub fn from_eye(position: Vec3, forward: Vec3, distance: f32, base: &CameraSettings) -> CameraSettings {
    let back = scale(normalize(forward), -1.0);
    let elevation = back[1].clamp(-1.0, 1.0).asin().to_degrees().clamp(-ELEVATION_LIMIT, ELEVATION_LIMIT);
    let horizontal = (back[0] * back[0] + back[2] * back[2]).sqrt();
    let azimuth = if horizontal > 1e-6 { back[0].atan2(back[2]).to_degrees() } else { base.azimuth };
    let mut s = CameraSettings { azimuth, elevation, distance, ..*base };
    // The target from the clamped direction, so that the position is exactly kept.
    set_target(&mut s, add(position, scale(direction(azimuth, elevation), -distance)));
    s
}

/// Settings brought within the bounds of the parameters (angles wrapped, elevation, distance,
/// field of view and target clamped).
pub fn sanitize(s: &CameraSettings) -> CameraSettings {
    let t = |v: f32| if v.is_finite() { v.clamp(-TARGET_LIMIT, TARGET_LIMIT) } else { 0.0 };
    CameraSettings {
        azimuth: wrap_degrees(s.azimuth),
        elevation: s.elevation.clamp(-ELEVATION_LIMIT, ELEVATION_LIMIT),
        distance: s.distance.clamp(DISTANCE_RANGE.0, DISTANCE_RANGE.1),
        fov: s.fov.clamp(FOV_RANGE.0, FOV_RANGE.1),
        target_x: t(s.target_x),
        target_y: t(s.target_y),
        target_z: t(s.target_z),
        roll: wrap_degrees(s.roll),
        shift_x: s.shift_x.clamp(-SHIFT_LIMIT, SHIFT_LIMIT),
        shift_y: s.shift_y.clamp(-SHIFT_LIMIT, SHIFT_LIMIT),
    }
}

/// Turn of the view for a mouse movement on screen, roll included: (yaw to the right, pitch up),
/// in the units of the movement.
fn screen_turn(roll: f32, dx: f32, dy: f32) -> (f32, f32) {
    let (sin, cos) = roll.to_radians().sin_cos();
    (dx * cos - dy * sin, -dx * sin - dy * cos)
}

/// Mouse look (flight): the camera stays in place and turns by `degrees_per_point` per point of
/// movement; the distance to the target is kept.
pub fn look(s: &CameraSettings, dx: f32, dy: f32, degrees_per_point: f32) -> CameraSettings {
    let p = position(s);
    let (yaw, pitch) = screen_turn(s.roll, dx, dy);
    let azimuth = wrap_degrees(s.azimuth - yaw * degrees_per_point);
    let elevation = (s.elevation - pitch * degrees_per_point).clamp(-ELEVATION_LIMIT, ELEVATION_LIMIT);
    let mut out = CameraSettings { azimuth, elevation, ..*s };
    set_target(&mut out, add(p, scale(direction(azimuth, elevation), -s.distance)));
    out
}

/// Movement asked by the flight keys, each axis from -1 to 1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Motion {
    /// Along the view direction (W / S).
    pub forward: f32,
    /// To the right of the screen (D / A).
    pub right: f32,
    /// World up (Space / Shift).
    pub up: f32,
}

impl Motion {
    pub fn is_zero(&self) -> bool {
        self.forward == 0.0 && self.right == 0.0 && self.up == 0.0
    }
}

/// Flight: the camera and its target move together by `amount` scene units per unit of
/// `motion` (the view direction and the distance are kept).
pub fn fly(s: &CameraSettings, motion: Motion, amount: f32) -> CameraSettings {
    let (f, right, _) = basis(s);
    let v = add(add(scale(f, motion.forward), scale(right, motion.right)), [0.0, motion.up, 0.0]);
    let mut out = *s;
    set_target(&mut out, add(target(s), scale(v, amount)));
    out
}

/// Roll by `degrees` (positive: the image turns counterclockwise), wrapped within -180..=180.
pub fn roll(s: &CameraSettings, degrees: f32) -> CameraSettings {
    CameraSettings { roll: wrap_degrees(s.roll + degrees), ..*s }
}

/// Orbit around the target (middle button): dragging to the right takes the camera to the left
/// of the scene (the scene turns with the mouse), dragging down raises the camera.
pub fn orbit(s: &CameraSettings, dx: f32, dy: f32, degrees_per_point: f32) -> CameraSettings {
    CameraSettings {
        azimuth: wrap_degrees(s.azimuth - dx * degrees_per_point),
        elevation: (s.elevation + dy * degrees_per_point).clamp(-ELEVATION_LIMIT, ELEVATION_LIMIT),
        ..*s
    }
}

/// Pan (Shift + middle button): the target moves in the plane of the screen so that the scene at
/// the target's depth follows the mouse. `view_height` is the height of the view in points.
pub fn pan(s: &CameraSettings, dx: f32, dy: f32, view_height: f32) -> CameraSettings {
    let (_, right, up) = basis(s);
    let units_per_point = 2.0 * s.distance * (s.fov.to_radians() * 0.5).tan() / view_height.max(1.0);
    let shift = add(scale(right, -dx * units_per_point), scale(up, dy * units_per_point));
    let mut out = *s;
    set_target(&mut out, add(target(s), shift));
    out
}

/// Zoom of the wheel: `notches` > 0 brings the camera closer (distance divided by 1.2 per notch).
pub fn zoom(s: &CameraSettings, notches: f32) -> CameraSettings {
    CameraSettings { distance: (s.distance * 1.2f32.powf(-notches)).clamp(DISTANCE_RANGE.0, DISTANCE_RANGE.1), ..*s }
}

/// Back to the origin: the target goes to (0, 0, 0), the view direction and the distance stay.
pub fn recenter(s: &CameraSettings) -> CameraSettings {
    CameraSettings { target_x: 0.0, target_y: 0.0, target_z: 0.0, ..*s }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    fn close3(a: Vec3, b: Vec3) -> bool {
        (0..3).all(|i| close(a[i], b[i]))
    }

    fn sample() -> CameraSettings {
        CameraSettings { azimuth: 30.0, elevation: 15.0, distance: 4.0, fov: 50.0, target_x: 1.0, target_y: -0.5, target_z: 2.0, roll: 0.0, ..CameraSettings::default() }
    }

    #[test]
    fn position_follows_the_engine_formula() {
        let s = CameraSettings { azimuth: 90.0, elevation: 0.0, distance: 2.0, ..CameraSettings::default() };
        assert!(close3(position(&s), [2.0, 0.0, 0.0]));
        let s = CameraSettings { azimuth: 0.0, elevation: 0.0, distance: 3.0, target_y: 1.0, ..CameraSettings::default() };
        assert!(close3(position(&s), [0.0, 1.0, 3.0]));
        assert!(close3(forward(&s), [0.0, 0.0, -1.0]));
    }

    #[test]
    fn eye_round_trip() {
        for s in [sample(), CameraSettings { azimuth: -170.0, elevation: -60.0, ..sample() }, CameraSettings { roll: 35.0, ..sample() }] {
            let back = from_eye(position(&s), forward(&s), s.distance, &s);
            assert!(close(back.azimuth, s.azimuth) && close(back.elevation, s.elevation), "{back:?}");
            assert!(close3(target(&back), target(&s)));
            assert!(close(back.roll, s.roll) && close(back.fov, s.fov) && close(back.distance, s.distance));
        }
        // An arbitrary viewpoint: position kept, target `distance` ahead.
        let base = CameraSettings::default();
        let s = from_eye([1.0, 2.0, 3.0], [1.0, -1.0, 0.0], 5.0, &base);
        assert!(close3(position(&s), [1.0, 2.0, 3.0]));
        let f = normalize([1.0, -1.0, 0.0]);
        assert!(close3(target(&s), add([1.0, 2.0, 3.0], scale(f, 5.0))));
    }

    #[test]
    fn a_vertical_view_is_clamped_and_keeps_the_position() {
        let s = from_eye([0.0, 5.0, 0.0], [0.0, -1.0, 0.0], 2.0, &CameraSettings { azimuth: 40.0, ..CameraSettings::default() });
        assert!(close(s.elevation, ELEVATION_LIMIT));
        assert!(close(s.azimuth, 40.0));
        assert!(close3(position(&s), [0.0, 5.0, 0.0]));
    }

    #[test]
    fn flight_moves_camera_and_target_together() {
        let s = sample();
        let moved = fly(&s, Motion { forward: 1.0, ..Default::default() }, 2.0);
        let expected = add(position(&s), scale(forward(&s), 2.0));
        assert!(close3(position(&moved), expected));
        assert!(close(moved.distance, s.distance) && close(moved.azimuth, s.azimuth) && close(moved.elevation, s.elevation));
        // Right is horizontal without roll, up is the world up.
        let r = fly(&s, Motion { right: 1.0, ..Default::default() }, 1.0);
        let d = [r.target_x - s.target_x, r.target_y - s.target_y, r.target_z - s.target_z];
        assert!(close(d[1], 0.0) && close(length(d), 1.0));
        // A camera looking down -z has +x on its right.
        let front = CameraSettings { azimuth: 0.0, elevation: 0.0, ..CameraSettings::default() };
        let r = fly(&front, Motion { right: 1.0, ..Default::default() }, 1.0);
        assert!(close3(target(&r), [1.0, 0.0, 0.0]));
        let u = fly(&s, Motion { up: -1.0, ..Default::default() }, 0.5);
        assert!(close(u.target_y, s.target_y - 0.5));
    }

    #[test]
    fn mouse_look_turns_in_place() {
        let s = sample();
        let turned = look(&s, 10.0, -5.0, 0.2);
        assert!(close3(position(&turned), position(&s)));
        assert!(close(turned.distance, s.distance));
        // Moving the mouse to the right turns the view to the right: the forward vector gains
        // some of the right axis.
        let (_, right, _) = basis(&s);
        let f = forward(&look(&s, 10.0, 0.0, 0.5));
        assert!(f[0] * right[0] + f[1] * right[1] + f[2] * right[2] > 0.0);
        // Moving the mouse up looks up.
        assert!(forward(&look(&s, 0.0, -10.0, 0.5))[1] > forward(&s)[1]);
        // Rolled by 90 degrees, a horizontal movement of the mouse pitches the view.
        let rolled = CameraSettings { roll: 90.0, ..s };
        let t = look(&rolled, 10.0, 0.0, 0.5);
        assert!(close(t.azimuth, rolled.azimuth));
        assert!(!close(t.elevation, rolled.elevation));
    }

    #[test]
    fn elevation_stays_within_its_bounds() {
        let s = sample();
        // Looking all the way up puts the camera below its target.
        assert!(close(look(&s, 0.0, -10_000.0, 1.0).elevation, -ELEVATION_LIMIT));
        assert!(close(look(&s, 0.0, 10_000.0, 1.0).elevation, ELEVATION_LIMIT));
        assert!(close(orbit(&s, 0.0, 10_000.0, 1.0).elevation, ELEVATION_LIMIT));
        assert!(close(orbit(&s, 0.0, -10_000.0, 1.0).elevation, -ELEVATION_LIMIT));
        assert!(close(sanitize(&CameraSettings { elevation: 120.0, ..s }).elevation, ELEVATION_LIMIT));
    }

    #[test]
    fn orbit_keeps_target_and_distance() {
        let s = sample();
        let o = orbit(&s, 20.0, 10.0, 0.5);
        assert!(close3(target(&o), target(&s)));
        assert!(close(o.distance, s.distance));
        assert!(close(o.azimuth, 20.0) && close(o.elevation, 20.0));
        assert!(close(length(add(position(&o), scale(target(&o), -1.0))), s.distance));
        // Wrapped azimuth.
        assert!(close(orbit(&CameraSettings { azimuth: -175.0, ..s }, 20.0, 0.0, 1.0).azimuth, 165.0));
    }

    #[test]
    fn pan_moves_the_target_in_the_screen_plane_proportionally_to_the_distance() {
        let s = sample();
        let p = pan(&s, 30.0, -12.0, 400.0);
        let d = [p.target_x - s.target_x, p.target_y - s.target_y, p.target_z - s.target_z];
        let f = forward(&s);
        assert!(close(d[0] * f[0] + d[1] * f[1] + d[2] * f[2], 0.0), "shift along the view: {d:?}");
        assert!(close(p.azimuth, s.azimuth) && close(p.distance, s.distance));
        // Dragging to the right moves the target to the left.
        let (_, right, _) = basis(&s);
        assert!(d[0] * right[0] + d[1] * right[1] + d[2] * right[2] < 0.0);
        let far = pan(&CameraSettings { distance: 8.0, ..s }, 30.0, -12.0, 400.0);
        let d_far = [far.target_x - s.target_x, far.target_y - s.target_y, far.target_z - s.target_z];
        assert!(close(length(d_far), 2.0 * length(d)));
        // Dragging over the whole height of the view moves the target by the visible height.
        let full = pan(&CameraSettings { roll: 0.0, ..s }, 0.0, 400.0, 400.0);
        let visible = 2.0 * s.distance * (s.fov.to_radians() * 0.5).tan();
        assert!(close(length([full.target_x - s.target_x, full.target_y - s.target_y, full.target_z - s.target_z]), visible));
    }

    #[test]
    fn zoom_is_multiplicative_and_bounded() {
        let s = sample();
        let z = zoom(&s, 1.0);
        assert!(close(z.distance, s.distance / 1.2));
        assert!(close(zoom(&z, -1.0).distance, s.distance));
        assert!(close(zoom(&s, 1000.0).distance, DISTANCE_RANGE.0));
        assert!(close(zoom(&s, -1000.0).distance, DISTANCE_RANGE.1));
        assert!(close3(target(&z), target(&s)));
    }

    #[test]
    fn roll_wraps_and_tilts_the_screen_axes() {
        let s = sample();
        assert!(close(roll(&s, 30.0).roll, 30.0));
        assert!(close(roll(&CameraSettings { roll: 170.0, ..s }, 20.0).roll, -170.0));
        let (_, right, up) = basis(&roll(&s, 90.0));
        let (_, right0, up0) = basis(&s);
        // Rolled by 90 degrees: the up axis takes the former right.
        assert!(close3(up, right0));
        assert!(close3(right, scale(up0, -1.0)));
    }

    #[test]
    fn recenter_and_sanitize() {
        let s = sample();
        let r = recenter(&s);
        assert!(close3(target(&r), [0.0; 3]) && close(r.azimuth, s.azimuth) && close(r.distance, s.distance));
        let wild = CameraSettings { azimuth: 540.0, distance: 0.0, fov: 200.0, target_x: 1e6, roll: -190.0, ..s };
        let c = sanitize(&wild);
        assert!(close(c.azimuth, 180.0) && close(c.distance, 0.1) && close(c.fov, 120.0) && close(c.target_x, 100.0) && close(c.roll, 170.0));
        assert!(close(wrap_degrees(-180.0), -180.0) && close(wrap_degrees(190.0), -170.0));
    }
}
