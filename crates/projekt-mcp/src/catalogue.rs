//! Catalogue des types de nœuds : la source unique de `describe_capabilities` (MCP) et de
//! `projekt --catalogue-json` (référence des nœuds du site de doc).

use projekt_graph::{NodeKindDef, registry};
use serde_json::{Value, json};

/// Version du format du catalogue, incrémentée à chaque changement incompatible.
pub const FORMAT_CATALOGUE: u32 = 1;

/// Tous les types de nœuds du registre, triés par identifiant.
pub fn types_de_noeuds() -> Vec<&'static NodeKindDef> {
    registry().list().collect()
}

/// Catalogue complet au format JSON : `format`, `projekt` (version de l'application) et
/// `types_de_noeuds`. Chaque type garde les noms du registre : `id` (kind), `libelle` (nom
/// affiché), `categorie`, `entrees` et `sorties` (`nom`, `type`, `optionnel`), `parametres`
/// (`id`, `libelle`, `type`, `defaut`, `min`, `max`, `unite`, `choix`), `canaux` (noms fixes
/// publiés, pour les nœuds Canaux) et `structurel`. `description` vient de `description`, la
/// description écrite pour l'interface (l'appelant la fournit : elle vit hors de ce crate).
pub fn catalogue_json(version_projekt: &str, description: impl Fn(&NodeKindDef) -> String) -> Value {
    let types: Vec<Value> = types_de_noeuds()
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
        "format": FORMAT_CATALOGUE,
        "projekt": version_projekt,
        "types_de_noeuds": types,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_catalogue_couvre_tout_le_registre() {
        let types = types_de_noeuds();
        assert!(types.len() > 40, "{} types seulement", types.len());
        assert!(types.windows(2).all(|p| p[0].id < p[1].id), "types non triés");
        let v = catalogue_json("9.9.9", |_| "texte".into());
        assert_eq!(v["format"], FORMAT_CATALOGUE);
        assert_eq!(v["projekt"], "9.9.9");
        assert_eq!(v["types_de_noeuds"].as_array().map(Vec::len), Some(types.len()));
    }

    #[test]
    fn un_type_decrit_ses_ports_et_ses_parametres() {
        let v = catalogue_json("x", |_| "texte".into());
        let mix = v["types_de_noeuds"].as_array().unwrap().iter().find(|t| t["id"] == "texture.mix").unwrap();
        assert_eq!(mix["libelle"], "Mélange");
        assert_eq!(mix["categorie"], "Texture");
        assert_eq!(mix["entrees"].as_array().map(Vec::len), Some(2));
        assert!(mix["parametres"].as_array().unwrap().iter().any(|p| p["id"] == "facteur"));
        let audio = v["types_de_noeuds"].as_array().unwrap().iter().find(|t| t["id"] == "audio.analyse").unwrap();
        assert_eq!(audio["canaux"][0], "basses");
        assert_eq!(mix["description"], "texte");
    }
}
