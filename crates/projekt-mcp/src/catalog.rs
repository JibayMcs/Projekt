//! Catalog of the node types: the single source of `describe_capabilities` (MCP) and of
//! `projekt --catalog-json` (node reference of the documentation site).

use projekt_graph::{NodeKindDef, registry};
use serde_json::{Value, json};

/// Version of the catalog format, bumped on every incompatible change.
pub const CATALOG_FORMAT: u32 = 1;

/// All the node types of the registry, sorted by id.
pub fn node_types() -> Vec<&'static NodeKindDef> {
    registry().list().collect()
}

/// Full catalog as JSON: `format`, `projekt` (application version) and `node_types`. Each
/// type keeps the names of the registry: `id` (kind), `label` (display name), `category`,
/// `inputs` and `outputs` (`name`, `type`, `optional`), `params` (`id`, `label`, `type`,
/// `default`, `min`, `max`, `unit`, `choices`, and `path` for a file or folder path:
/// `kind` `file` with its `extensions`, or `folder`), `channels` (published fixed names, for Channels
/// nodes) and `structural`. `description` comes from `description`, the description written
/// for the interface (the caller provides it: it lives outside this crate).
pub fn catalog_json(projekt_version: &str, description: impl Fn(&NodeKindDef) -> String) -> Value {
    let types: Vec<Value> = node_types()
        .into_iter()
        .map(|def| {
            let mut v = serde_json::to_value(def).unwrap_or(Value::Null);
            if let Value::Object(m) = &mut v {
                m.insert("description".into(), Value::String(description(def)));
            }
            v
        })
        .collect();
    json!({
        "format": CATALOG_FORMAT,
        "projekt": projekt_version,
        "node_types": types,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_covers_the_whole_registry() {
        let types = node_types();
        assert!(types.len() > 40, "only {} types", types.len());
        assert!(types.windows(2).all(|p| p[0].id < p[1].id), "types not sorted");
        let v = catalog_json("9.9.9", |_| "text".into());
        assert_eq!(v["format"], CATALOG_FORMAT);
        assert_eq!(v["projekt"], "9.9.9");
        assert_eq!(v["node_types"].as_array().map(Vec::len), Some(types.len()));
    }

    #[test]
    fn a_type_describes_its_ports_and_params() {
        let v = catalog_json("x", |_| "text".into());
        let mix = v["node_types"].as_array().unwrap().iter().find(|t| t["id"] == "texture.mix").unwrap();
        assert_eq!(mix["label"], "Mélange");
        assert_eq!(mix["category"], "Texture");
        assert_eq!(mix["inputs"].as_array().map(Vec::len), Some(2));
        assert!(mix["params"].as_array().unwrap().iter().any(|p| p["id"] == "factor"));
        let audio = v["node_types"].as_array().unwrap().iter().find(|t| t["id"] == "audio.analysis").unwrap();
        assert_eq!(audio["channels"][0], "bass");
        assert_eq!(mix["description"], "text");
        let param = |kind: &str, id: &str| {
            let t = v["node_types"].as_array().unwrap().iter().find(|t| t["id"] == kind).unwrap();
            t["params"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap().clone()
        };
        assert_eq!(param("output.file", "folder")["path"]["kind"], "folder");
        assert_eq!(param("texture.text", "font")["path"]["extensions"][0], "ttf");
    }
}
