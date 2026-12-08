//! Components saved in `*.projekt-comp` files, and the local library (a
//! configuration folder, see `Configuration::components`). Importing builds a
//! batch of commands (`ComponentFile::import_command`): a single undo step.

use std::path::{Path, PathBuf};

use projekt_i18n::t;
use projekt_graph::{ComponentFile, Graph, NodeId, component};

/// Library component: displayed name and file.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub name: String,
    pub path: PathBuf,
}

/// Writes component `c` to the file `path` (`.projekt-comp` extension added if needed).
pub fn export_component(g: &Graph, c: NodeId, path: &Path) -> Result<PathBuf, String> {
    let file = g.export_component(c).map_err(|e| e.to_string())?;
    let mut path = path.to_path_buf();
    if path.extension().is_none_or(|e| e != component::EXTENSION) {
        let name = format!("{}.{}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), component::EXTENSION);
        path.set_file_name(name);
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| t!("io.create", path = parent.display(), error = e))?;
    }
    std::fs::write(&path, file.to_json()).map_err(|e| t!("io.write", path = path.display(), error = e))?;
    Ok(path)
}

/// Saves component `c` in the library `folder`, under its name (characters
/// forbidden in a file name replaced). An existing file of the same name is replaced.
pub fn save_in(g: &Graph, c: NodeId, folder: &Path) -> Result<PathBuf, String> {
    let name = g.node(c).map(|n| n.name.clone()).unwrap_or_default();
    export_component(g, c, &folder.join(name_of_file(&name)))
}

/// Reads a component file.
pub fn read(path: &Path) -> Result<ComponentFile, String> {
    let text = std::fs::read_to_string(path).map_err(|e| t!("io.read", path = path.display(), error = e))?;
    ComponentFile::from_json(&text).map_err(|e| format!("{} : {e}", path.display()))
}

/// Library components, sorted by name (unreadable files are ignored).
pub fn list(folder: &Path) -> Vec<Input> {
    let Ok(it) = std::fs::read_dir(folder) else { return vec![] };
    let mut v: Vec<Input> = it
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == component::EXTENSION))
        .filter_map(|p| read(&p).ok().map(|f| Input { name: f.name().to_string(), path: p }))
        .collect();
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.path.cmp(&b.path)));
    v
}

/// Component name made usable as a file name.
pub(crate) fn name_of_file(name: &str) -> String {
    let own: String = name.trim().chars().map(|c| if c.is_alphanumeric() || " -_.".contains(c) { c } else { '_' }).collect();
    if own.trim_matches('.').is_empty() { "composant".into() } else { own }
}

#[cfg(test)]
mod tests {
    use projekt_graph::{Command, History};

    use super::*;

    #[test]
    fn a_component_saved_in_the_library_can_be_reimported() {
        let folder = std::env::temp_dir().join(format!("projekt-library-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut h = History::new(Graph::new());
        let b = h.apply(Command::AddNode { kind: "texture.noise".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        let f = h.apply(Command::AddNode { kind: "texture.blur".into(), position: [200.0, 0.0], name: None }).unwrap().created.unwrap();
        h.apply(Command::Connect { from: (b, "output".into()), to: (f, "input".into()) }).unwrap();
        let c = h.apply(Command::Group { nodes: vec![f], name: Some("Soft blur / v2".into()) }).unwrap().created.unwrap();
        let path = save_in(h.graph(), c, &folder).unwrap();
        assert_eq!(path.extension().unwrap(), "projekt-comp");
        assert_eq!(path.file_name().unwrap().to_string_lossy(), "Soft blur _ v2.projekt-comp");
        // A foreign file in the folder is ignored.
        std::fs::write(folder.join("other.projekt-comp"), "not json").unwrap();
        let list = list(&folder);
        assert_eq!(list, vec![Input { name: "Soft blur / v2".into(), path: path.clone() }]);
        // Import into another project: a single undo step.
        let file = read(&path).unwrap();
        let mut other = History::new(Graph::new());
        let (cmd, new) = file.import_command(other.graph(), [10.0, 20.0], None).unwrap();
        other.apply(cmd).unwrap();
        assert!(other.graph().is_component(new));
        assert_eq!(other.graph().inputs_of(new), h.graph().inputs_of(c));
        other.undo().unwrap();
        assert_eq!(other.graph().nodes().count(), 0);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
