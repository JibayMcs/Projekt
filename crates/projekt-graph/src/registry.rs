//! Registre des types de nœuds : une donnée interrogeable (le MCP la listera).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::types::{ParamDef, ParamValue, PortType};

/// Port d'entrée ou de sortie d'un type de nœud.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortDef {
    pub nom: String,
    #[serde(rename = "type")]
    pub type_: PortType,
    /// Une entrée optionnelle peut rester sans lien.
    pub optionnel: bool,
}

/// Définition d'un type de nœud.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeKindDef {
    pub id: String,
    pub libelle: String,
    pub categorie: String,
    pub entrees: Vec<PortDef>,
    pub sorties: Vec<PortDef>,
    pub parametres: Vec<ParamDef>,
}

impl NodeKindDef {
    pub fn entree(&self, nom: &str) -> Option<&PortDef> {
        self.entrees.iter().find(|p| p.nom == nom)
    }
    pub fn sortie(&self, nom: &str) -> Option<&PortDef> {
        self.sorties.iter().find(|p| p.nom == nom)
    }
    pub fn parametre(&self, id: &str) -> Option<&ParamDef> {
        self.parametres.iter().find(|p| p.id == id)
    }
}

fn port(nom: &str, type_: PortType, optionnel: bool) -> PortDef {
    PortDef { nom: nom.into(), type_, optionnel }
}

fn def(
    id: &str,
    libelle: &str,
    categorie: &str,
    entrees: Vec<PortDef>,
    sorties: Vec<PortDef>,
    parametres: Vec<ParamDef>,
) -> NodeKindDef {
    NodeKindDef {
        id: id.into(),
        libelle: libelle.into(),
        categorie: categorie.into(),
        entrees,
        sorties,
        parametres,
    }
}

/// Ensemble des types de nœuds connus.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Registry {
    kinds: BTreeMap<String, NodeKindDef>,
}

impl Registry {
    pub fn get(&self, id: &str) -> Option<&NodeKindDef> {
        self.kinds.get(id)
    }

    /// Tous les types, triés par identifiant.
    pub fn list(&self) -> impl Iterator<Item = &NodeKindDef> {
        self.kinds.values()
    }

    /// Types d'une catégorie (sert aux tests du registre).
    #[cfg(test)]
    pub fn par_categorie(&self, categorie: &str) -> Vec<&NodeKindDef> {
        self.list().filter(|k| k.categorie == categorie).collect()
    }

    pub fn register(&mut self, kind: NodeKindDef) {
        self.kinds.insert(kind.id.clone(), kind);
    }

    /// Registre des nœuds du prototype.
    pub fn builtin() -> Self {
        use PortType::{Canaux, Texture};
        let mut r = Self::default();
        r.register(def(
            "texture.couleur",
            "Couleur",
            "Texture",
            vec![],
            vec![port("sortie", Texture, false)],
            vec![ParamDef::new("couleur", "Couleur", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0]))],
        ));
        r.register(def(
            "texture.bruit",
            "Bruit",
            "Texture",
            vec![],
            vec![port("sortie", Texture, false)],
            vec![
                ParamDef::new("echelle", "Échelle", ParamValue::Float(4.0)).plage(0.01, 100.0),
                ParamDef::new("vitesse", "Vitesse", ParamValue::Float(0.1)).plage(-10.0, 10.0),
                ParamDef::new("graine", "Graine", ParamValue::Int(0)).plage(0.0, 65535.0),
            ],
        ));
        let mut params = vec![ParamDef::new(
            "code",
            "Code WGSL",
            ParamValue::Texte(
                "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(uv, 0.0, 1.0); }".into(),
            ),
        )];
        for i in 1..=4 {
            params.push(ParamDef::new(&format!("p{i}"), &format!("Paramètre {i}"), ParamValue::Float(0.0)));
        }
        r.register(def(
            "texture.shader",
            "Shader",
            "Texture",
            vec![port("a", Texture, true), port("b", Texture, true)],
            vec![port("sortie", Texture, false)],
            params,
        ));
        r.register(def(
            "texture.mix",
            "Mélange",
            "Texture",
            vec![port("a", Texture, false), port("b", Texture, false)],
            vec![port("sortie", Texture, false)],
            vec![ParamDef::new("facteur", "Facteur", ParamValue::Float(0.5)).plage(0.0, 1.0)],
        ));
        r.register(def(
            "sortie.ecran",
            "Sortie écran",
            "Sortie",
            vec![port("entree", Texture, false)],
            vec![],
            vec![],
        ));
        r.register(def(
            "valeur.lfo",
            "LFO",
            "Valeur",
            vec![],
            vec![port("sortie", Canaux, false)],
            vec![
                // 0 sinus, 1 triangle, 2 carré, 3 dent de scie
                ParamDef::new("forme", "Forme", ParamValue::Int(0)).plage(0.0, 3.0),
                ParamDef::new("frequence", "Fréquence", ParamValue::Float(1.0))
                    .plage(0.0, 100.0)
                    .unite("Hz"),
                ParamDef::new("amplitude", "Amplitude", ParamValue::Float(1.0)).plage(0.0, 10.0),
            ],
        ));
        r
    }
}

/// Registre global des types intégrés.
pub fn registry() -> &'static Registry {
    static REG: OnceLock<Registry> = OnceLock::new();
    REG.get_or_init(Registry::builtin)
}
