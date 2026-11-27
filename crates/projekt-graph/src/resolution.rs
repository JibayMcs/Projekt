//! Résolution et format des textures, par nœud.
//!
//! Tout nœud qui produit une texture porte quatre paramètres communs, ajoutés par le
//! registre (voir [`parametres_communs`]) :
//! - `tex_resolution` : [`ModeResolution`] (héritée par défaut, projet ou fixée) ;
//! - `tex_largeur`, `tex_hauteur` : la taille quand elle est fixée ;
//! - `tex_format` : [`FormatTexture`] (`Rgba16Float` par défaut, ou `Rgba8`).
//!
//! « Héritée » reprend la résolution de la première entrée Texture reliée (dans l'ordre
//! des entrées de la définition) ; sans entrée reliée, c'est celle du projet. Le format,
//! lui, n'est pas hérité : il est celui que fixe le nœud.

use serde::{Deserialize, Serialize};

use crate::types::{ParamDef, ParamValue};
use crate::{Graph, NodeId, PortType, registry};

pub const PARAM_RESOLUTION: &str = "tex_resolution";
pub const PARAM_LARGEUR: &str = "tex_largeur";
pub const PARAM_HAUTEUR: &str = "tex_hauteur";
pub const PARAM_FORMAT: &str = "tex_format";

/// Préfixe réservé aux paramètres communs : un nœud ne doit pas l'utiliser pour les siens.
pub const PREFIXE_COMMUN: &str = "tex_";

/// Côté maximal d'une texture (projet ou nœud).
pub const COTE_MAX: u32 = 8192;

/// Résolution d'un nouveau projet.
pub const RESOLUTION_PROJET_DEFAUT: [u32; 2] = [1920, 1080];

/// Résolution des projets enregistrés avant que la résolution du projet soit réglable
/// (fichier sans champ `resolution`) : c'était la résolution fixe du moteur, elle est
/// conservée pour que ces projets se rendent à l'identique.
pub const RESOLUTION_HISTORIQUE: [u32; 2] = [1280, 720];

/// D'où un nœud tient la résolution de sa texture (valeur du paramètre `tex_resolution`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModeResolution {
    /// Celle de la première entrée Texture reliée, sinon celle du projet.
    Heritee = 0,
    /// Celle du projet.
    Projet = 1,
    /// `tex_largeur` x `tex_hauteur`.
    Fixee = 2,
}

impl ModeResolution {
    pub fn depuis_entier(v: i32) -> Self {
        match v {
            1 => Self::Projet,
            2 => Self::Fixee,
            _ => Self::Heritee,
        }
    }
}

/// Format de la texture d'un nœud (valeur du paramètre `tex_format`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FormatTexture {
    /// Flottant 16 bits par composante, linéaire (défaut).
    #[default]
    Rgba16Float = 0,
    /// 8 bits par composante, normalisé, linéaire.
    Rgba8 = 1,
}

impl FormatTexture {
    pub fn depuis_entier(v: i32) -> Self {
        match v {
            1 => Self::Rgba8,
            _ => Self::Rgba16Float,
        }
    }
}

/// Résolution et format de la texture de sortie d'un nœud.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SortieTexture {
    pub largeur: u32,
    pub hauteur: u32,
    pub format: FormatTexture,
}

/// Les paramètres communs à tous les nœuds Texture, avec leurs valeurs par défaut.
pub fn parametres_communs() -> Vec<ParamDef> {
    let cote = |id: &str, libelle: &str, v: u32| {
        ParamDef::new(id, libelle, ParamValue::Int(v as i32)).plage(1.0, COTE_MAX as f32).unite("px")
    };
    vec![
        ParamDef::new(PARAM_RESOLUTION, "Résolution", ParamValue::Int(ModeResolution::Heritee as i32))
            .choix(&["Héritée de l'entrée", "Projet", "Fixée"]),
        cote(PARAM_LARGEUR, "Largeur", RESOLUTION_PROJET_DEFAUT[0]),
        cote(PARAM_HAUTEUR, "Hauteur", RESOLUTION_PROJET_DEFAUT[1]),
        ParamDef::new(PARAM_FORMAT, "Format", ParamValue::Int(FormatTexture::Rgba16Float as i32))
            .choix(&["RGBA 16 bits flottant", "RGBA 8 bits"]),
    ]
}

pub(crate) fn resolution_valide(r: [u32; 2]) -> bool {
    r.iter().all(|c| (1..=COTE_MAX).contains(c))
}

impl Graph {
    /// Paramètre entier d'un nœud, ou sa valeur par défaut.
    fn param_entier(&self, id: NodeId, param: &str) -> Option<i32> {
        let n = self.node(id)?;
        let v = match n.params.get(param) {
            Some(v) => v.clone(),
            None => registry().get(&n.kind)?.parametre(param)?.defaut.clone(),
        };
        match v {
            ParamValue::Int(i) => Some(i),
            _ => None,
        }
    }

    /// Nœud relié à la première entrée Texture de `id` (ordre des entrées de la définition).
    pub fn premiere_entree_texture(&self, id: NodeId) -> Option<NodeId> {
        let def = registry().get(&self.node(id)?.kind)?;
        def.entrees.iter().filter(|p| p.type_ == PortType::Texture).find_map(|p| {
            self.links().find(|l| l.to.node == id && l.to.port == p.nom).map(|l| l.from.node)
        })
    }

    /// Résolution et format de la texture produite par `id` (`None` si le nœud ne produit
    /// pas de texture), pour une résolution de projet `projet`. `amont` donne ceux des
    /// nœuds amont déjà résolus : le moteur s'en sert en suivant l'ordre topologique.
    pub fn resoudre_sortie_texture(
        &self,
        id: NodeId,
        projet: [u32; 2],
        amont: impl Fn(NodeId) -> Option<SortieTexture>,
    ) -> Option<SortieTexture> {
        let n = self.node(id)?;
        if !registry().get(&n.kind)?.produit_une_texture() {
            return None;
        }
        let format = FormatTexture::depuis_entier(self.param_entier(id, PARAM_FORMAT).unwrap_or(0));
        let [pl, ph] = projet;
        let (largeur, hauteur) = match ModeResolution::depuis_entier(self.param_entier(id, PARAM_RESOLUTION).unwrap_or(0)) {
            ModeResolution::Projet => (pl, ph),
            ModeResolution::Fixee => {
                let c = |p| self.param_entier(id, p).unwrap_or(1).clamp(1, COTE_MAX as i32) as u32;
                (c(PARAM_LARGEUR), c(PARAM_HAUTEUR))
            }
            ModeResolution::Heritee => {
                let base = match self.premiere_entree_texture(id).and_then(amont) {
                    Some(s) => (s.largeur, s.hauteur),
                    None => (pl, ph),
                };
                self.cadre(id, base)
            }
        };
        Some(SortieTexture { largeur, hauteur, format })
    }

    /// Valeur d'un paramètre (celle du nœud, sinon le défaut du registre).
    fn valeur_parametre(&self, id: NodeId, param: &str) -> Option<ParamValue> {
        let n = self.node(id)?;
        match n.params.get(param) {
            Some(v) => Some(v.clone()),
            None => registry().get(&n.kind)?.parametre(param).map(|p| p.defaut.clone()),
        }
    }

    /// Taille `base` ajustée au recadrage du nœud, s'il en a un (sinon `base` telle quelle).
    fn cadre(&self, id: NodeId, (largeur, hauteur): (u32, u32)) -> (u32, u32) {
        let Some(cadrage) = self.node(id).and_then(|n| registry().get(&n.kind)).and_then(|d| d.cadrage.clone()) else {
            return (largeur, hauteur);
        };
        let proportion = |param: &str| match self.valeur_parametre(id, param) {
            Some(ParamValue::Float(f)) => f,
            Some(ParamValue::Int(i)) => i as f32,
            _ => 0.0,
        };
        let l = (largeur as f32 * (1.0 - proportion(&cadrage.gauche) - proportion(&cadrage.droite)).max(0.0)).round();
        let h = (hauteur as f32 * (1.0 - proportion(&cadrage.haut) - proportion(&cadrage.bas)).max(0.0)).round();
        ((l as u32).clamp(1, COTE_MAX), (h as u32).clamp(1, COTE_MAX))
    }

    /// Comme [`Graph::resoudre_sortie_texture`] avec la résolution du projet, en résolvant
    /// l'amont récursivement.
    pub fn sortie_texture(&self, id: NodeId) -> Option<SortieTexture> {
        self.resoudre_sortie_texture(id, self.resolution(), |amont| self.sortie_texture(amont))
    }
}
