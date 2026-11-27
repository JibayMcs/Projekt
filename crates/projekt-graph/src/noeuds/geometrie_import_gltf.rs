//! Import glTF : maillages (et texture de couleur de base) d'un fichier `.gltf` ou `.glb`.

use super::geometrie_commun::{avec_apercu, flottant, nouveau};
use crate::{NodeKindDef, ParamDef, ParamValue, definir_noeud};

fn definition() -> NodeKindDef {
    avec_apercu(
        nouveau("geometrie.import_gltf", "Import glTF")
            .avec_parametre(ParamDef::new(
                "fichier",
                "Fichier (.gltf ou .glb ; chemin relatif au projet)",
                ParamValue::Texte(String::new()),
            ))
            .avec_parametre(flottant("echelle", "Échelle", 1.0, 0.0001, 10000.0)),
    )
}

definir_noeud!(definition);
