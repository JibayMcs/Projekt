//! Drag and drop of files from the file manager: the file type (its
//! extension, and for `.ply` its header) gives the node to create, at the point where the file
//! is dropped. Dropped on an existing node, a file fills the path parameter that accepts it.
//! `.txt` and `.csv` create nothing: too many other files use these extensions (the point cloud
//! node still reads them, chosen with "Browse..." or dropped on it).

use std::path::{Path, PathBuf};

use projekt_graph::{Graph, NodeId, component, registry};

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
const POINT_CLOUD: &[&str] = &["las", "laz", "xyz", "pts"];
const SPLATS: &[&str] = &["splat", "spz"];
const SUBTITLES: &[&str] = &["srt", "lrc"];

/// Decides what a file becomes from its extension (case-insensitive). A `.ply` file is read
/// (header only) to tell Gaussian splats from a point cloud or a mesh.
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
    } else if ext == "obj" {
        Some(Drop::Node("geometry.import_obj"))
    } else if ext == "ply" {
        Some(Drop::Node(ply_kind(path)))
    } else if POINT_CLOUD.contains(&ext) {
        Some(Drop::Node("geometry.import_point_cloud"))
    } else if SPLATS.contains(&ext) {
        Some(Drop::Node("geometry.import_splats"))
    } else if SUBTITLES.contains(&ext) {
        Some(Drop::Node("texture.subtitles"))
    } else {
        None
    }
}

/// Node of a `.ply` file. An unreadable header goes to the point cloud node, which reports
/// the read error.
fn ply_kind(path: &Path) -> &'static str {
    if projekt_engine::ply::ply_is_gaussian_splat(path).unwrap_or(false) {
        "geometry.import_splats"
    } else {
        "geometry.import_point_cloud"
    }
}

/// Parameter filled by dropping `path` on the node `node`: the first of its path parameters
/// that accepts it and is not in `taken` (already filled by the same drop). On a component,
/// its exposed parameters are looked at. Returns the node that owns the parameter.
pub fn target_param(g: &Graph, node: NodeId, path: &Path, is_folder: bool, taken: &[(NodeId, String)]) -> Option<(NodeId, String)> {
    let accepts = |owner: NodeId, p: &projekt_graph::ParamDef| {
        p.path.as_ref().is_some_and(|k| k.accepts(path, is_folder)) && !taken.iter().any(|(n, id)| *n == owner && *id == p.id)
    };
    if g.is_component(node) {
        return g.exposed_params(node).into_iter().find(|(_, n, p)| accepts(*n, p)).map(|(_, n, p)| (n, p.id));
    }
    let def = registry().get(&g.node(node)?.kind)?;
    def.params.iter().find(|p| accepts(node, p)).map(|p| (node, p.id.clone()))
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
        assert_eq!(c("texturedMesh.OBJ"), Some(Drop::Node("geometry.import_obj")));
        for name in ["a.las", "a.LAZ", "a.xyz", "a.pts", "missing.ply"] {
            assert_eq!(c(name), Some(Drop::Node("geometry.import_point_cloud")), "{name}");
        }
        for name in ["a.splat", "a.SPZ"] {
            assert_eq!(c(name), Some(Drop::Node("geometry.import_splats")), "{name}");
        }
        assert_eq!(c("table.csv"), None);
        assert_eq!(c("blur.projekt-comp"), Some(Drop::Component));
        assert_eq!(c("sun.projekt"), Some(Drop::Project));
        assert_eq!(c("notes.txt"), None);
        assert_eq!(c("no_extension"), None);
    }

    #[test]
    fn every_created_node_exists_and_has_a_file_parameter() {
        for ext in ["mp4", "png", "mp3", "gltf", "obj", "ply", "las", "splat"] {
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
    fn a_ply_header_tells_splats_from_point_clouds() {
        let folder = std::env::temp_dir().join(format!("projekt-drop-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let write = |name: &str, properties: &[&str]| {
            let lines: String = properties.iter().map(|p| format!("property float {p}\n")).collect();
            let file = folder.join(name);
            std::fs::write(&file, format!("ply\nformat ascii 1.0\nelement vertex 0\n{lines}end_header\n")).unwrap();
            file
        };
        let cloud = write("cloud.ply", &["x", "y", "z"]);
        let splats = write("splats.PLY", &["x", "y", "z", "f_dc_0", "opacity", "scale_0", "rot_0"]);
        assert_eq!(classify(&cloud), Some(Drop::Node("geometry.import_point_cloud")));
        assert_eq!(classify(&splats), Some(Drop::Node("geometry.import_splats")));
        std::fs::remove_dir_all(&folder).unwrap();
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
    fn a_file_dropped_on_a_node_targets_the_parameter_that_accepts_it() {
        let mut h = projekt_graph::History::new(Graph::new());
        let mut add = |kind: &str| {
            let cmd = h.graph().add_command(kind, [0.0, 0.0], None).unwrap();
            h.apply(cmd).unwrap().created.unwrap()
        };
        let text = add("texture.text");
        let subtitles = add("texture.subtitles");
        let output = add("output.file");
        let cloud = add("geometry.import_point_cloud");
        let color = add("texture.color");
        let g = h.graph().clone();
        let target = |node: NodeId, path: &str, folder: bool| target_param(&g, node, Path::new(path), folder, &[]);
        assert_eq!(target(text, "/f/a.TTF", false), Some((text, "font".into())));
        assert_eq!(target(subtitles, "/f/a.otf", false), Some((subtitles, "font".into())));
        assert_eq!(target(subtitles, "/f/a.lrc", false), Some((subtitles, "file".into())));
        assert_eq!(target(output, "/f/renders", true), Some((output, "folder".into())));
        assert_eq!(target(cloud, "/f/a.csv", false), Some((cloud, "file".into())));
        assert_eq!(target(output, "/f/a.mp4", false), None);
        assert_eq!(target(text, "/f/a.png", false), None);
        assert_eq!(target(color, "/f/a.ttf", false), None);
        assert_eq!(target(NodeId(9999), "/f/a.ttf", false), None);
        // A parameter already filled by this drop is not filled twice.
        assert_eq!(target_param(&g, text, Path::new("/f/b.ttf"), false, &[(text, "font".into())]), None);
    }

    #[test]
    fn subtitle_files_create_a_subtitles_node() {
        for name in ["a.srt", "a.LRC"] {
            assert_eq!(classify(Path::new(name)), Some(Drop::Node("texture.subtitles")), "{name}");
        }
        assert_eq!(classify(Path::new("a.ttf")), None);
    }

    #[test]
    fn the_summary_describes_the_files() {
        let r = summary(&[PathBuf::from("/x/a.mp3"), PathBuf::from("/x/b.zip")]);
        assert!(r.contains("a.mp3 : nœud « Lecteur audio »"), "{r}");
        assert!(r.contains("1 fichier(s) non pris en charge"), "{r}");
        assert_eq!(positions([0.0, 0.0], 3)[2], [72.0, 72.0]);
    }
}
