//! Drag and drop of files from the file manager: the file type (its
//! extension) gives the node to create, at the point where the file is dropped.

use std::path::{Path, PathBuf};

use projekt_graph::component;

/// What a dropped file becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drop {
    /// A node of this type, whose `file` parameter is the path.
    Node(&'static str),
    /// `.projekt-comp` component to import.
    Component,
    /// `.projekt` project to open.
    Project,
}

const VIDEO: &[&str] = &["mp4", "mov", "mkv", "webm", "avi", "m4v"];
const IMAGE: &[&str] = &["png", "jpg", "jpeg", "webp"];
const AUDIO: &[&str] = &["mp3", "wav", "flac", "ogg", "m4a", "aac"];
const GLTF: &[&str] = &["gltf", "glb"];

/// Decides what a file becomes from its extension (case-insensitive).
pub fn classify(path: &Path) -> Option<Drop> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    let ext = ext.as_str();
    if ext == component::EXTENSION {
        Some(Drop::Component)
    } else if ext == "projekt" {
        Some(Drop::Project)
    } else if VIDEO.contains(&ext) {
        Some(Drop::Node("texture.video"))
    } else if IMAGE.contains(&ext) {
        Some(Drop::Node("texture.image"))
    } else if AUDIO.contains(&ext) {
        Some(Drop::Node("audio.player"))
    } else if GLTF.contains(&ext) {
        Some(Drop::Node("geometry.import_gltf"))
    } else {
        None
    }
}

/// Sentence describing what dropping these files will create (overlay while hovering).
pub fn summary(paths: &[PathBuf]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut unknown = 0;
    for c in paths {
        let name = c
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match classify(c) {
            Some(Drop::Node(kind)) => {
                let label = projekt_graph::registry()
                    .get(kind)
                    .map_or(kind.to_string(), |k| k.label.clone());
                parts.push(projekt_i18n::t!("drop.node_created", name = name, label = label));
            }
            Some(Drop::Component) => parts.push(projekt_i18n::t!("drop.component_imported", name = name)),
            Some(Drop::Project) => parts.push(projekt_i18n::t!("drop.project_opened", name = name)),
            None => unknown += 1,
        }
    }
    if unknown > 0 {
        parts.push(projekt_i18n::t!("drop.unsupported", unknown = unknown));
    }
    parts.join("\n")
}

/// Value of the `file` parameter: relative to the project folder when the file is inside it
/// (the project stays movable with its media), absolute otherwise.
pub fn path_for_project(file: &Path, folder_project: Option<&Path>) -> String {
    let relative = folder_project
        .and_then(|d| file.strip_prefix(d).ok())
        .filter(|r| !r.as_os_str().is_empty());
    relative
        .unwrap_or(file)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Positions of the nodes created by dropping several files: cascaded so they do not
/// overlap.
pub fn positions(origin: [f32; 2], n: usize) -> Vec<[f32; 2]> {
    (0..n)
        .map(|i| [origin[0] + 36.0 * i as f32, origin[1] + 36.0 * i as f32])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_give_the_right_node() {
        let c = |s: &str| classify(Path::new(s));
        assert_eq!(c("a/clip.MP4"), Some(Drop::Node("texture.video")));
        assert_eq!(c("photo.jpeg"), Some(Drop::Node("texture.image")));
        assert_eq!(c("sound.flac"), Some(Drop::Node("audio.player")));
        assert_eq!(c("model.glb"), Some(Drop::Node("geometry.import_gltf")));
        assert_eq!(c("blur.projekt-comp"), Some(Drop::Component));
        assert_eq!(c("sun.projekt"), Some(Drop::Project));
        assert_eq!(c("notes.txt"), None);
        assert_eq!(c("no_extension"), None);
    }

    #[test]
    fn every_created_node_exists_and_has_a_file_parameter() {
        for ext in ["mp4", "png", "mp3", "gltf"] {
            let Some(Drop::Node(kind)) = classify(Path::new(&format!("x.{ext}"))) else {
                panic!("{ext}")
            };
            let def = projekt_graph::registry()
                .get(kind)
                .unwrap_or_else(|| panic!("{kind}"));
            assert!(def.param("file").is_some(), "{kind}");
        }
    }

    #[test]
    fn the_path_is_relative_to_the_project_when_inside_it() {
        let project = Path::new("/home/a/project");
        assert_eq!(
            path_for_project(Path::new("/home/a/project/media/v.mp4"), Some(project)),
            "media/v.mp4"
        );
        assert_eq!(
            path_for_project(Path::new("/elsewhere/v.mp4"), Some(project)),
            "/elsewhere/v.mp4"
        );
        assert_eq!(
            path_for_project(Path::new("/elsewhere/v.mp4"), None),
            "/elsewhere/v.mp4"
        );
    }

    #[test]
    fn the_summary_describes_the_files() {
        let r = summary(&[PathBuf::from("/x/a.mp3"), PathBuf::from("/x/b.zip")]);
        assert!(r.contains("a.mp3 : nœud « Lecteur audio »"), "{r}");
        assert!(r.contains("1 fichier(s) non pris en charge"), "{r}");
        assert_eq!(positions([0.0, 0.0], 3)[2], [72.0, 72.0]);
    }
}
