//! Data of the orbit camera kept in text parameters: the keyframed trajectory of
//! `channels.camera3d` (`path`) and the saved viewpoints of every 3D camera (`views`). Pure
//! functions, shared by the engine (sampling) and the app (editing).
//!
//! - `path`: `[{"t": 0, "azimuth": 0, ..., "roll": 0, "i": "linear"}, ...]` where `t` is the
//!   project time in seconds and `i` the interpolation of the segment that starts at this key
//!   (`linear` by default, `smooth` or `constant`). Before the first key and after the last one,
//!   their values are held.
//! - `views`: `[{"name": "Face", "azimuth": 0, ..., "roll": 0}, ...]`.
//!
//! An empty text is an empty list. A setting omitted in the JSON takes the default of the
//! parameter of the same name.

use serde::{Deserialize, Serialize};

/// Two keys closer than this (in seconds) are the same key.
pub const KEY_TIME_TOLERANCE: f64 = 0.01;

/// Channel published at 1 next to the settings by a node whose camera must be taken as it is
/// (`channels.projector_align`): the elevation then goes up to 90 degrees and the field of view
/// is not limited to the range of the parameters.
pub const EXACT_CAMERA_CHANNEL: &str = "exact_camera";

/// The settings of the camera, named like the parameters and the channels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CameraSettings {
    pub azimuth: f32,
    pub elevation: f32,
    pub distance: f32,
    pub fov: f32,
    pub target_x: f32,
    pub target_y: f32,
    pub target_z: f32,
    pub roll: f32,
    /// Lens shift: the image slides to the right by this many image widths, so what is in front of
    /// the lens moves to the left (0.5: it is on the left edge). 0: symmetrical projection.
    pub shift_x: f32,
    /// Same upwards, in image heights (0.5: what is in front of the lens is on the bottom edge).
    pub shift_y: f32,
}

impl Default for CameraSettings {
    /// The defaults of the camera parameters.
    fn default() -> Self {
        Self { azimuth: 25.0, elevation: 20.0, distance: 3.0, fov: 45.0, target_x: 0.0, target_y: 0.0, target_z: 0.0, roll: 0.0, shift_x: 0.0, shift_y: 0.0 }
    }
}

impl CameraSettings {
    /// Ids of the settings, in the order of [`CameraSettings::values`].
    pub const NAMES: [&'static str; 10] =
        ["azimuth", "elevation", "distance", "fov", "target_x", "target_y", "target_z", "roll", "shift_x", "shift_y"];

    pub fn values(&self) -> [f32; 10] {
        [
            self.azimuth,
            self.elevation,
            self.distance,
            self.fov,
            self.target_x,
            self.target_y,
            self.target_z,
            self.roll,
            self.shift_x,
            self.shift_y,
        ]
    }

    /// Settings from their [`CameraSettings::values`].
    pub fn from_values(values: [f32; 10]) -> Self {
        let [azimuth, elevation, distance, fov, target_x, target_y, target_z, roll, shift_x, shift_y] = values;
        Self { azimuth, elevation, distance, fov, target_x, target_y, target_z, roll, shift_x, shift_y }
    }

    fn is_finite(&self) -> bool {
        self.values().iter().all(|v| v.is_finite())
    }
}

/// Interpolation of the segment that starts at a key.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CameraInterpolation {
    #[default]
    Linear,
    Smooth,
    Constant,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CameraKey {
    /// Project time, in seconds.
    pub t: f64,
    #[serde(flatten)]
    pub settings: CameraSettings,
    #[serde(rename = "i", default)]
    pub interpolation: CameraInterpolation,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraView {
    pub name: String,
    #[serde(flatten)]
    pub settings: CameraSettings,
}

/// Smooth step of a progress from 0 to 1 (the `smooth` interpolation of the keys).
pub fn smoothstep(u: f32) -> f32 {
    u * u * (3.0 - 2.0 * u)
}

/// Angle at `u` between `a` and `b` (degrees) by the shortest way, brought back within
/// `-limit..=limit` by whole turns. The ends return `a` and `b` unchanged.
fn angle(a: f32, b: f32, u: f32, limit: f32) -> f32 {
    if u <= 0.0 {
        return a;
    }
    if u >= 1.0 {
        return b;
    }
    let mut v = a + ((b - a + 180.0).rem_euclid(360.0) - 180.0) * u;
    while v > limit {
        v -= 360.0;
    }
    while v < -limit {
        v += 360.0;
    }
    v
}

/// Settings between `a` (`u` = 0) and `b` (`u` = 1), `u` clamped to that range. The azimuth and
/// the roll turn by the shortest way. Used by the trajectory and by the fade between viewpoints;
/// ease `u` with [`smoothstep`] for a soft start and end.
pub fn interpolate_settings(a: &CameraSettings, b: &CameraSettings, u: f32) -> CameraSettings {
    let u = u.clamp(0.0, 1.0);
    let line = |a: f32, b: f32| if u >= 1.0 { b } else { a + (b - a) * u };
    CameraSettings {
        azimuth: angle(a.azimuth, b.azimuth, u, 360.0),
        elevation: line(a.elevation, b.elevation),
        distance: line(a.distance, b.distance),
        fov: line(a.fov, b.fov),
        target_x: line(a.target_x, b.target_x),
        target_y: line(a.target_y, b.target_y),
        target_z: line(a.target_z, b.target_z),
        roll: angle(a.roll, b.roll, u, 180.0),
        shift_x: line(a.shift_x, b.shift_x),
        shift_y: line(a.shift_y, b.shift_y),
    }
}

fn parse_list<T: for<'a> Deserialize<'a>>(text: &str) -> Result<Vec<T>, String> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(text).map_err(|e| e.to_string())
}

fn write_list<T: Serialize>(list: &[T]) -> String {
    if list.is_empty() {
        return String::new();
    }
    serde_json::to_string(list).expect("plain data serializes")
}

/// Reads the `path` parameter, keys sorted by time.
pub fn parse_path(text: &str) -> Result<Vec<CameraKey>, String> {
    let bad = |e: String| projekt_i18n::t!("engine.channels.camera3d.bad_path", e = e);
    let mut keys: Vec<CameraKey> = parse_list(text).map_err(bad)?;
    if let Some(n) = keys.iter().position(|k| !k.t.is_finite() || !k.settings.is_finite()) {
        return Err(bad(format!("#{}", n + 1)));
    }
    keys.sort_by(|a, b| a.t.total_cmp(&b.t));
    Ok(keys)
}

/// Text of the `path` parameter (empty without keys).
pub fn write_path(keys: &[CameraKey]) -> String {
    write_list(keys)
}

/// Inserts a key at time `t`, or replaces the key already there (within
/// [`KEY_TIME_TOLERANCE`]). `keys` stays sorted; returns the index of the key.
pub fn set_key(keys: &mut Vec<CameraKey>, t: f64, settings: CameraSettings, interpolation: CameraInterpolation) -> usize {
    let key = CameraKey { t, settings, interpolation };
    let nearest = keys
        .iter()
        .enumerate()
        .map(|(i, k)| (i, (k.t - t).abs()))
        .filter(|&(_, d)| d <= KEY_TIME_TOLERANCE)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((i, _)) = nearest {
        keys.remove(i);
    }
    let i = keys.partition_point(|k| k.t <= t);
    keys.insert(i, key);
    i
}

/// Removes the key at `index`; `None` if there is none.
pub fn remove_key(keys: &mut Vec<CameraKey>, index: usize) -> Option<CameraKey> {
    (index < keys.len()).then(|| keys.remove(index))
}

/// Settings of the trajectory at time `t` (keys sorted by time); `None` without keys.
pub fn sample_path(keys: &[CameraKey], t: f64) -> Option<CameraSettings> {
    let (first, last) = (keys.first()?, keys.last()?);
    if t <= first.t {
        return Some(first.settings);
    }
    if t >= last.t {
        return Some(last.settings);
    }
    let i = keys.partition_point(|k| k.t <= t) - 1;
    let (a, b) = (&keys[i], &keys[i + 1]);
    let u = ((t - a.t) / (b.t - a.t)) as f32;
    let eased = match a.interpolation {
        CameraInterpolation::Constant => return Some(a.settings),
        CameraInterpolation::Linear => u,
        CameraInterpolation::Smooth => smoothstep(u),
    };
    Some(interpolate_settings(&a.settings, &b.settings, eased))
}

/// Reads the `views` parameter, in the saved order.
pub fn parse_views(text: &str) -> Result<Vec<CameraView>, String> {
    let bad = |e: String| projekt_i18n::t!("engine.channels.camera3d.bad_views", e = e);
    let views: Vec<CameraView> = parse_list(text).map_err(bad)?;
    if let Some(n) = views.iter().position(|v| !v.settings.is_finite()) {
        return Err(bad(format!("#{}", n + 1)));
    }
    Ok(views)
}

/// Text of the `views` parameter (empty without viewpoints).
pub fn write_views(views: &[CameraView]) -> String {
    write_list(views)
}

/// Names of the viewpoints, in order.
pub fn view_names(views: &[CameraView]) -> Vec<&str> {
    views.iter().map(|v| v.name.as_str()).collect()
}

/// Saves a viewpoint: at the end of the list, or over the one of the same name. Returns its
/// index; `None` if the name is blank.
pub fn add_view(views: &mut Vec<CameraView>, name: &str, settings: CameraSettings) -> Option<usize> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    if let Some(i) = views.iter().position(|v| v.name == name) {
        views[i].settings = settings;
        return Some(i);
    }
    views.push(CameraView { name: name.to_string(), settings });
    Some(views.len() - 1)
}

/// Renames the viewpoint at `index`. False (nothing changes) if there is none, or if the name
/// is blank or taken by another viewpoint.
pub fn rename_view(views: &mut [CameraView], index: usize, name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() || views.iter().enumerate().any(|(i, v)| i != index && v.name == name) {
        return false;
    }
    let Some(view) = views.get_mut(index) else { return false };
    view.name = name.to_string();
    true
}

/// Removes the viewpoint at `index`; `None` if there is none.
pub fn remove_view(views: &mut Vec<CameraView>, index: usize) -> Option<CameraView> {
    (index < views.len()).then(|| views.remove(index))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(azimuth: f32, distance: f32, roll: f32) -> CameraSettings {
        CameraSettings { azimuth, distance, roll, ..Default::default() }
    }

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    #[test]
    fn the_path_is_sorted_and_round_trips() {
        let keys = parse_path(r#"[{"t":4,"distance":8,"i":"smooth"},{"t":0,"azimuth":10}]"#).unwrap();
        assert_eq!(keys.iter().map(|k| k.t).collect::<Vec<_>>(), [0.0, 4.0]);
        assert_eq!(keys[0].settings, at(10.0, 3.0, 0.0), "omitted settings take the defaults");
        assert_eq!(keys[0].interpolation, CameraInterpolation::Linear);
        assert_eq!(keys[1].interpolation, CameraInterpolation::Smooth);
        assert_eq!(parse_path(&write_path(&keys)).unwrap(), keys);
        assert!(parse_path("").unwrap().is_empty());
        assert!(parse_path("[]").unwrap().is_empty());
        assert_eq!(write_path(&[]), "");
        assert!(parse_path("not json").is_err());
        assert!(parse_path(r#"[{"azimuth":1}]"#).is_err(), "a key needs a time");
        assert!(parse_path(r#"[{"t":0,"i":"bezier"}]"#).is_err());
        assert!(parse_path(r#"[{"t":0,"distance":1e39}]"#).is_err());
    }

    #[test]
    fn sampling_interpolates_and_holds_the_ends() {
        let keys = parse_path(
            r#"[{"t":1,"distance":2,"i":"linear"},{"t":3,"distance":6,"i":"smooth"},{"t":5,"distance":10,"i":"constant"},{"t":7,"distance":20}]"#,
        )
        .unwrap();
        let distance = |t: f64| sample_path(&keys, t).unwrap().distance;
        approx(distance(-1.0), 2.0);
        approx(distance(2.0), 4.0);
        approx(distance(3.5), 6.0 + 4.0 * 0.15625);
        approx(distance(6.9), 10.0);
        approx(distance(7.0), 20.0);
        approx(distance(100.0), 20.0);
        assert!(sample_path(&[], 0.0).is_none());
    }

    #[test]
    fn angles_take_the_shortest_way() {
        let (a, b) = (at(170.0, 3.0, 170.0), at(-170.0, 3.0, -170.0));
        let half = interpolate_settings(&a, &b, 0.5);
        approx(half.azimuth, 180.0);
        approx(half.roll, 180.0);
        approx(interpolate_settings(&a, &b, 0.75).roll, -175.0);
        approx(interpolate_settings(&at(10.0, 3.0, 0.0), &at(350.0, 3.0, 0.0), 0.5).azimuth, 0.0);
        approx(interpolate_settings(&at(350.0, 3.0, 0.0), &at(30.0, 3.0, 0.0), 0.75).azimuth, 20.0);
        // The ends are exact.
        assert_eq!(interpolate_settings(&a, &b, 0.0), a);
        assert_eq!(interpolate_settings(&a, &b, 1.0), b);
        assert_eq!(interpolate_settings(&a, &b, 2.0), b);
    }

    #[test]
    fn keys_are_inserted_replaced_and_removed() {
        let mut keys = Vec::new();
        let linear = CameraInterpolation::Linear;
        assert_eq!(set_key(&mut keys, 4.0, at(1.0, 3.0, 0.0), linear), 0);
        assert_eq!(set_key(&mut keys, 1.0, at(2.0, 3.0, 0.0), linear), 0);
        assert_eq!(set_key(&mut keys, 2.0, at(3.0, 3.0, 0.0), linear), 1);
        // Same time (within the tolerance): replaced.
        assert_eq!(set_key(&mut keys, 2.005, at(9.0, 3.0, 0.0), CameraInterpolation::Constant), 1);
        assert_eq!(keys.len(), 3);
        assert_eq!((keys[1].t, keys[1].settings.azimuth, keys[1].interpolation), (2.005, 9.0, CameraInterpolation::Constant));
        assert_eq!(remove_key(&mut keys, 0).unwrap().t, 1.0);
        assert!(remove_key(&mut keys, 5).is_none());
        assert_eq!(keys.len(), 2);
    }

    #[test]
    fn viewpoints_are_listed_added_renamed_and_removed() {
        let mut views = parse_views("").unwrap();
        assert_eq!(add_view(&mut views, " Face ", at(0.0, 3.0, 0.0)), Some(0));
        assert_eq!(add_view(&mut views, "Dessus", at(0.0, 5.0, 0.0)), Some(1));
        assert_eq!(add_view(&mut views, "Face", at(15.0, 3.0, 0.0)), Some(0));
        assert_eq!(add_view(&mut views, "  ", at(0.0, 3.0, 0.0)), None);
        assert_eq!(view_names(&views), ["Face", "Dessus"]);
        assert_eq!(views[0].settings.azimuth, 15.0);
        assert!(!rename_view(&mut views, 0, "Dessus"));
        assert!(!rename_view(&mut views, 0, ""));
        assert!(!rename_view(&mut views, 7, "Profil"));
        assert!(rename_view(&mut views, 0, "Profil"));
        let text = write_views(&views);
        assert_eq!(parse_views(&text).unwrap(), views);
        assert_eq!(remove_view(&mut views, 0).unwrap().name, "Profil");
        assert!(remove_view(&mut views, 3).is_none());
        assert!(parse_views("{").is_err());
    }
}
