//! Registre des types de nœuds : une donnée interrogeable (le MCP la listera).
//!
//! Les définitions ne sont pas listées ici : chaque fichier de `src/noeuds/` déclare les
//! siennes avec [`definir_noeud!`](crate::definir_noeud), et [`Registry::builtin`] les
//! collecte toutes. Ajouter un nœud = ajouter un fichier.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::resolution;
use crate::types::{ParamDef, PortType};

/// Port d'entrée ou de sortie d'un type de nœud.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortDef {
    pub nom: String,
    #[serde(rename = "type")]
    pub type_: PortType,
    /// Une entrée optionnelle peut rester sans lien.
    pub optionnel: bool,
}

/// Recadrage proportionnel d'une texture d'entrée (nœud `texture.recadrage`) : les quatre
/// paramètres, de nom donné, valent des proportions (0 à 1) retirées de chaque bord. En
/// mode de résolution « Héritée », la sortie a la taille de l'entrée recadrée.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CadrageEntree {
    pub gauche: String,
    pub droite: String,
    pub haut: String,
    pub bas: String,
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
    /// Résolution de sortie ajustée au recadrage (absent pour la plupart des nœuds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cadrage: Option<CadrageEntree>,
    /// Nœud structurel (composant, entrée ou sortie de composant) : il organise le graphe
    /// mais n'est jamais évalué (le moteur suit les liens à travers lui).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub structurel: bool,
    /// Noms des canaux publiés par un nœud Canaux, quand ils sont fixes (vide sinon : les
    /// canaux dépendent alors des paramètres du nœud, ou d'un calcul à l'exécution).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub canaux: Vec<String>,
}

impl NodeKindDef {
    /// Définition vide, à compléter par les méthodes `avec_*`.
    pub fn new(id: &str, libelle: &str, categorie: &str) -> Self {
        Self {
            id: id.into(),
            libelle: libelle.into(),
            categorie: categorie.into(),
            entrees: vec![],
            sorties: vec![],
            parametres: vec![],
            cadrage: None,
            structurel: false,
            canaux: vec![],
        }
    }

    /// Déclare un canal publié par le type (nœud Canaux à noms fixes).
    pub fn avec_canal(mut self, nom: &str) -> Self {
        self.canaux.push(nom.into());
        self
    }

    /// Marque le type comme structurel (voir [`NodeKindDef::structurel`]).
    pub fn structurel(mut self) -> Self {
        self.structurel = true;
        self
    }

    /// La résolution de sortie suit le recadrage décrit par ces quatre paramètres.
    pub fn avec_cadrage(mut self, gauche: &str, droite: &str, haut: &str, bas: &str) -> Self {
        self.cadrage = Some(CadrageEntree { gauche: gauche.into(), droite: droite.into(), haut: haut.into(), bas: bas.into() });
        self
    }

    /// Ajoute une entrée obligatoire (l'évaluation signale l'erreur tant qu'elle n'est pas reliée).
    pub fn avec_entree(mut self, nom: &str, type_: PortType) -> Self {
        self.entrees.push(PortDef { nom: nom.into(), type_, optionnel: false });
        self
    }

    /// Ajoute une entrée optionnelle.
    pub fn avec_entree_optionnelle(mut self, nom: &str, type_: PortType) -> Self {
        self.entrees.push(PortDef { nom: nom.into(), type_, optionnel: true });
        self
    }

    pub fn avec_sortie(mut self, nom: &str, type_: PortType) -> Self {
        self.sorties.push(PortDef { nom: nom.into(), type_, optionnel: false });
        self
    }

    pub fn avec_parametre(mut self, p: ParamDef) -> Self {
        self.parametres.push(p);
        self
    }

    pub fn entree(&self, nom: &str) -> Option<&PortDef> {
        self.entrees.iter().find(|p| p.nom == nom)
    }
    pub fn sortie(&self, nom: &str) -> Option<&PortDef> {
        self.sorties.iter().find(|p| p.nom == nom)
    }
    pub fn parametre(&self, id: &str) -> Option<&ParamDef> {
        self.parametres.iter().find(|p| p.id == id)
    }

    /// Vrai si le nœud produit une texture (au moins une sortie Texture) : il porte alors
    /// les paramètres communs de résolution et de format (voir [`crate::resolution`]).
    pub fn produit_une_texture(&self) -> bool {
        self.sorties.iter().any(|p| p.type_ == PortType::Texture)
    }
}

/// Inscription d'un type de nœud, déposée par [`definir_noeud!`](crate::definir_noeud).
pub struct EnregistrementNoeud {
    pub definition: fn() -> NodeKindDef,
}

inventory::collect!(EnregistrementNoeud);

/// Déclare la définition d'un type de nœud, depuis n'importe quel fichier du crate (en
/// pratique `src/noeuds/<nom>.rs`). L'argument est une fonction `fn() -> NodeKindDef`.
///
/// ```ignore
/// fn definition() -> NodeKindDef {
///     NodeKindDef::new("texture.exemple", "Exemple", "Texture").avec_sortie("sortie", PortType::Texture)
/// }
/// definir_noeud!(definition);
/// ```
#[macro_export]
macro_rules! definir_noeud {
    ($definition:path) => {
        $crate::inventory::submit! {
            $crate::EnregistrementNoeud { definition: $definition }
        }
    };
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

    /// Ajoute un type. Un nœud Texture reçoit les paramètres communs de résolution et de
    /// format, à la suite des siens.
    pub fn register(&mut self, mut kind: NodeKindDef) {
        if kind.produit_une_texture() {
            for p in resolution::parametres_communs() {
                if kind.parametre(&p.id).is_none() {
                    kind.parametres.push(p);
                }
            }
        }
        self.kinds.insert(kind.id.clone(), kind);
    }

    /// Registre de tous les nœuds déclarés par [`definir_noeud!`](crate::definir_noeud).
    ///
    /// Panique si deux définitions portent le même identifiant (erreur de programmation,
    /// détectée par les tests).
    pub fn builtin() -> Self {
        let mut r = Self::default();
        for e in inventory::iter::<EnregistrementNoeud> {
            let def = (e.definition)();
            assert!(r.get(&def.id).is_none(), "type de nœud « {} » défini deux fois", def.id);
            r.register(def);
        }
        r
    }
}

/// Registre global des types intégrés.
pub fn registry() -> &'static Registry {
    static REG: OnceLock<Registry> = OnceLock::new();
    REG.get_or_init(Registry::builtin)
}
