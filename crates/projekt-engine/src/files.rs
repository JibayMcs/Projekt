//! Helpers shared by nodes that read a file (image, video): project-relative paths
//! and fitting a source into the output texture.

use std::path::{Path, PathBuf};

/// Real path of a file designated by a parameter: a relative path is read from the
/// project file's folder (otherwise from the current folder).
pub fn resolve_path(path: &str, project_folder: Option<&Path>) -> PathBuf {
    let c = Path::new(path.trim());
    match project_folder {
        Some(d) if c.is_relative() => d.join(c),
        _ => c.to_path_buf(),
    }
}

/// Writes `path` relative to the project folder when it is inside it (or below),
/// so the project stays movable along with its media. Otherwise, the path is returned as is.
pub fn relativize(path: &str, project_folder: &Path) -> String {
    let c = Path::new(path.trim());
    if c.is_absolute()
        && let Ok(r) = c.strip_prefix(project_folder)
        && !r.as_os_str().is_empty()
    {
        return r.to_string_lossy().into_owned();
    }
    path.to_string()
}

/// How to place a source of a different aspect ratio into the output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// Covers the whole output, the source overflows and is cropped.
    Fill,
    /// The whole source is visible, the rest of the output is transparent.
    ShowAll,
    /// Distorts the source to cover the output exactly.
    Stretch,
}

impl Fit {
    /// From the value of the fit parameter (its three choices, in the order of the UI list).
    pub fn from_int(i: i32) -> Self {
        match i {
            1 => Fit::ShowAll,
            2 => Fit::Stretch,
            _ => Fit::Fill,
        }
    }

    /// Coordinate scale: `source_uv = (output_uv - 0.5) * scale + 0.5`. A
    /// scale greater than 1 on an axis leaves edges outside the source (transparent).
    pub fn scale(self, source: (u32, u32), output: (u32, u32)) -> [f32; 2] {
        let rs = source.0.max(1) as f32 / source.1.max(1) as f32;
        let ro = output.0.max(1) as f32 / output.1.max(1) as f32;
        let wide = rs > ro;
        match self {
            Fit::Stretch => [1.0, 1.0],
            Fit::ShowAll => {
                if wide { [1.0, rs / ro] } else { [ro / rs, 1.0] }
            }
            Fit::Fill => {
                if wide { [ro / rs, 1.0] } else { [1.0, rs / ro] }
            }
        }
    }
}

/// Shared WGSL code: coordinate in the source, and the "inside the source" test.
/// `scale` vient de [`Fit::scale`].
pub const WGSL_FIT: &str = r#"
fn source_uv(uv: vec2<f32>, scale: vec2<f32>) -> vec2<f32> {
    return (uv - vec2<f32>(0.5)) * scale + vec2<f32>(0.5);
}
fn in_source(c: vec2<f32>) -> bool {
    return c.x >= 0.0 && c.x <= 1.0 && c.y >= 0.0 && c.y <= 1.0;
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_relative_to_the_project() {
        let d = Path::new("/projets/live");
        assert_eq!(resolve_path("media/a.png", Some(d)), PathBuf::from("/projets/live/media/a.png"));
        assert_eq!(resolve_path("/x/a.png", Some(d)), PathBuf::from("/x/a.png"));
        assert_eq!(resolve_path("a.png", None), PathBuf::from("a.png"));
        assert_eq!(relativize("/projets/live/media/a.png", d), "media/a.png");
        assert_eq!(relativize("/autre/a.png", d), "/autre/a.png");
        assert_eq!(relativize("media/a.png", d), "media/a.png");
    }

    #[test]
    fn fits() {
        // 2:1 source in a 1:1 output.
        let (s, o) = ((200, 100), (100, 100));
        assert_eq!(Fit::Stretch.scale(s, o), [1.0, 1.0]);
        assert_eq!(Fit::ShowAll.scale(s, o), [1.0, 2.0]);
        assert_eq!(Fit::Fill.scale(s, o), [0.5, 1.0]);
        // Same ratio: nothing changes.
        assert_eq!(Fit::Fill.scale((16, 9), (1920, 1080)), [1.0, 1.0]);
        assert_eq!(Fit::ShowAll.scale((16, 9), (1920, 1080)), [1.0, 1.0]);
    }
}
