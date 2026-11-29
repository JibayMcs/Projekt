//! Le contrat d'un opérateur : ce que le moteur lui donne ([`Contexte`]) et ce qu'il rend
//! ([`Resultat`]). Chaque type de nœud du registre a un opérateur, déclaré par
//! [`operateur!`](crate::operateur) dans un fichier de `src/operateurs/` ; le moteur crée
//! une instance par nœud du graphe et la garde tant que le nœud existe.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use projekt_graph::{FormatTexture, Node, NodeId, NodeKindDef, ParamValue};

use crate::compute::PipelineCompute;
use crate::geometrie::Geometrie;
use crate::liaisons::{Liaison, TypeLiaison};
use crate::plein_ecran::{PipelinePleinEcran, Uniformes};
use crate::rendu3d::{Cible3d, ConfigRendu3d, Dessin, PipelineRendu3d};

/// Ce que fait un nœud à chaque recalcul. L'instance est propre au nœud : ses champs sont
/// son état persistant d'une image à l'autre (image précédente pour la rétroaction,
/// décodeur vidéo, pipeline compilé à partir d'un code utilisateur...).
pub trait Operateur {
    /// Appelée une fois, à la création de l'instance, avant la première évaluation.
    fn preparer(&mut self, _device: &wgpu::Device) {}

    /// Vrai si le résultat dépend du temps : le nœud est alors recalculé dès que le temps
    /// change, même si ni ses paramètres ni ses entrées n'ont changé.
    fn temporel(&self, _params: &Params<'_>) -> bool {
        false
    }

    /// Calcule le résultat du nœud. Pour un nœud Texture, la texture de sortie (à la bonne
    /// résolution et au bon format) est dans [`Contexte::sortie`].
    ///
    /// Une erreur (`Err(message)`) est portée par le nœud ([`crate::Engine::erreur`]) et
    /// n'arrête jamais le rendu : le nœud garde sa dernière image valide.
    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String>;

    /// Faux tant que le nœud attend une donnée externe pour produire son image (première image
    /// d'une vidéo pas encore décodée). Le rendu hors ligne (`--snapshot`) attend qu'il soit prêt.
    fn pret(&self) -> bool {
        true
    }

    /// Texte d'information affiché sur le nœud, relevé après chaque évaluation (par exemple
    /// l'accélérateur, la résolution et la cadence d'une vidéo).
    fn info(&self) -> Option<String> {
        None
    }

    /// Niveau RMS capté avant gain, relevé après chaque évaluation : `Some` seulement quand le nœud
    /// capte un périphérique ouvert (diagnostic de silence, indépendant de `gain`). Par défaut, aucun.
    fn niveau_capte(&self) -> Option<f32> {
        None
    }

    /// Textures des sorties Texture autres que la principale (`sortie`), par nom de port : les
    /// nœuds en aval reliés à ce port les reçoivent à la place de la texture de sortie. Relevées
    /// après chaque évaluation ; l'opérateur les crée et les remplit lui-même (le moteur ne
    /// les gère pas). Le `format` d'un [`TextureNoeud`] secondaire est indicatif.
    /// Commande envoyée au nœud depuis l'extérieur (interface, MCP), hors paramètres : par
    /// exemple `lecture`, `pause` ou `aller_a` pour `audio.lecteur`. Par défaut, aucune.
    fn commande(&mut self, nom: &str, _valeur: f32) -> Result<(), String> {
        Err(format!("ce nœud n'a pas de commande « {nom} »"))
    }

    fn textures_secondaires(&self) -> Vec<(String, TextureNoeud)> {
        Vec::new()
    }
}

/// Ce qu'une évaluation a produit.
#[derive(Debug, Clone, PartialEq)]
pub enum Resultat {
    /// La texture de sortie a été dessinée.
    Image,
    /// Valeur scalaire (nœud `valeur.lfo`) : elle devient le canal `valeur`.
    Valeur(f32),
    /// Canaux nommés (nœuds Canaux) : `(nom, valeur)`, dans l'ordre de la liste.
    Canaux(Vec<(String, f32)>),
    /// Géométrie produite (nœuds Geometrie) : elle devient la valeur du port de sortie `Geometrie`
    /// pour les nœuds en aval. Le nœud a aussi dessiné son aperçu dans la texture de sortie.
    Geometrie(Rc<Geometrie>),
    /// Le nœud montre la texture reçue sur cette entrée, sans copie (ex. `sortie.ecran`).
    Relais(String),
    /// Rien n'a changé : les dépendants gardent leur résultat.
    Inchange,
}

/// Fabrique d'opérateurs pour un type de nœud, déposée par [`operateur!`](crate::operateur).
pub struct FabriqueOperateur {
    /// Identifiant du type de nœud (celui du registre de `projekt-graph`).
    pub kind: &'static str,
    pub creer: fn() -> Box<dyn Operateur>,
}

inventory::collect!(FabriqueOperateur);

/// Fabrique générique pour un opérateur qui a une valeur par défaut.
pub fn creer_par_defaut<T: Operateur + Default + 'static>() -> Box<dyn Operateur> {
    Box::new(T::default())
}

/// Fabrique enregistrée pour un type de nœud.
pub fn fabrique(kind: &str) -> Option<&'static FabriqueOperateur> {
    inventory::iter::<FabriqueOperateur>.into_iter().find(|f| f.kind == kind)
}

/// Toutes les fabriques enregistrées (sert aux tests de cohérence avec le registre).
pub fn fabriques() -> impl Iterator<Item = &'static FabriqueOperateur> {
    inventory::iter::<FabriqueOperateur>.into_iter()
}

/// Déclare l'opérateur d'un type de nœud, depuis n'importe quel fichier du crate (en
/// pratique `src/operateurs/<nom>.rs`) :
///
/// ```ignore
/// operateur!("texture.couleur", Couleur);            // Couleur: Operateur + Default
/// operateur!("texture.x", fabrique = creer_x);       // fn creer_x() -> Box<dyn Operateur>
/// ```
#[macro_export]
macro_rules! operateur {
    ($kind:literal, fabrique = $creer:path) => {
        $crate::inventory::submit! {
            $crate::FabriqueOperateur { kind: $kind, creer: $creer }
        }
    };
    ($kind:literal, $type:ty) => {
        $crate::inventory::submit! {
            $crate::FabriqueOperateur { kind: $kind, creer: $crate::creer_par_defaut::<$type> }
        }
    };
}

/// Paramètres d'un nœud, valeurs par défaut du registre comprises.
#[derive(Clone, Copy)]
pub struct Params<'a> {
    noeud: &'a Node,
    def: Option<&'a NodeKindDef>,
    /// Valeurs des paramètres liés à un canal, résolues pour cette évaluation.
    resolus: Option<&'a BTreeMap<String, ParamValue>>,
}

impl<'a> Params<'a> {
    pub fn new(noeud: &'a Node, def: Option<&'a NodeKindDef>) -> Self {
        Self { noeud, def, resolus: None }
    }

    /// Mêmes paramètres, les paramètres liés à un canal prenant leur valeur résolue.
    pub fn avec_resolus(self, resolus: &'a BTreeMap<String, ParamValue>) -> Self {
        Self { resolus: Some(resolus), ..self }
    }

    /// Valeur du paramètre (celle du nœud, sinon le défaut du registre, sinon `Float(0)`).
    /// Empreinte de tous les paramètres (valeurs du nœud et valeurs liées résolues) : change
    /// dès qu'un paramètre change. Sert aux opérateurs qui mettent leur résultat en cache.
    pub fn empreinte(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        format!("{:?}", self.noeud.params).hash(&mut h);
        format!("{:?}", self.resolus).hash(&mut h);
        h.finish()
    }

    pub fn valeur(&self, id: &str) -> ParamValue {
        if let Some(v) = self.resolus.and_then(|r| r.get(id)) {
            return v.clone();
        }
        self.noeud.params.get(id).cloned().unwrap_or_else(|| {
            self.def.and_then(|k| k.parametre(id)).map(|p| p.defaut.clone()).unwrap_or(ParamValue::Float(0.0))
        })
    }

    /// Flottant (un entier est converti), 0 sinon.
    pub fn float(&self, id: &str) -> f32 {
        match self.valeur(id) {
            ParamValue::Float(f) => f,
            ParamValue::Int(i) => i as f32,
            _ => 0.0,
        }
    }

    /// Entier (un flottant est tronqué), 0 sinon.
    pub fn entier(&self, id: &str) -> i32 {
        match self.valeur(id) {
            ParamValue::Int(i) => i,
            ParamValue::Float(f) => f as i32,
            _ => 0,
        }
    }

    pub fn booleen(&self, id: &str) -> bool {
        matches!(self.valeur(id), ParamValue::Bool(true))
    }

    pub fn vec2(&self, id: &str) -> [f32; 2] {
        match self.valeur(id) {
            ParamValue::Vec2(v) => v,
            _ => [0.0; 2],
        }
    }

    pub fn vec3(&self, id: &str) -> [f32; 3] {
        match self.valeur(id) {
            ParamValue::Vec3(v) => v,
            _ => [0.0; 3],
        }
    }

    /// Couleur RGBA linéaire, noir opaque si le paramètre n'est pas une couleur.
    pub fn couleur(&self, id: &str) -> [f32; 4] {
        match self.valeur(id) {
            ParamValue::Couleur(c) => c,
            _ => [0.0, 0.0, 0.0, 1.0],
        }
    }

    pub fn texte(&self, id: &str) -> String {
        match self.valeur(id) {
            ParamValue::Texte(t) => t,
            _ => String::new(),
        }
    }
}

/// Une texture : vue, taille et format.
#[derive(Clone)]
pub struct TextureNoeud {
    pub texture: wgpu::Texture,
    pub vue: wgpu::TextureView,
    pub largeur: u32,
    pub hauteur: u32,
    pub format: FormatTexture,
}

/// Ce qui arrive sur une entrée reliée.
#[derive(Clone, Default)]
pub struct Entree {
    /// Texture du nœud amont (entrées Texture).
    pub texture: Option<TextureNoeud>,
    /// Premier canal du nœud amont (rétrocompatible avec les entrées scalaires).
    pub valeur: Option<f32>,
    /// Tous les canaux nommés du nœud amont (entrées Canaux).
    pub canaux: Vec<(String, f32)>,
    /// Géométrie du nœud amont (entrées Geometrie).
    pub geometrie: Option<Rc<Geometrie>>,
}

/// Ressources partagées par tous les opérateurs : sampler, texture vide, pipelines en cache.
pub struct Ressources {
    pub(crate) sampler: wgpu::Sampler,
    pub(crate) vide: wgpu::TextureView,
    pipelines: HashMap<(String, wgpu::TextureFormat), Result<Rc<PipelinePleinEcran>, String>>,
    pipelines_compute: HashMap<String, Result<Rc<PipelineCompute>, String>>,
    pipelines_3d: HashMap<(String, wgpu::TextureFormat), Result<Rc<PipelineRendu3d>, String>>,
}

impl Ressources {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("projekt.sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let vide = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("projekt.vide"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        Self { sampler, vide, pipelines: HashMap::new(), pipelines_compute: HashMap::new(), pipelines_3d: HashMap::new() }
    }
}

/// Format wgpu d'un format de texture de nœud.
pub fn format_wgpu(f: FormatTexture) -> wgpu::TextureFormat {
    match f {
        FormatTexture::Rgba16Float => wgpu::TextureFormat::Rgba16Float,
        FormatTexture::Rgba8 => wgpu::TextureFormat::Rgba8Unorm,
    }
}

/// Tout ce dont un opérateur dispose pour une évaluation.
pub struct Contexte<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    /// Encodeur de l'image en cours : soumis une fois tous les nœuds encodés.
    pub encodeur: &'a mut wgpu::CommandEncoder,
    pub noeud: NodeId,
    pub params: Params<'a>,
    /// Temps en secondes.
    pub temps: f32,
    /// Durée écoulée depuis le calcul précédent de ce nœud, en secondes (0 au premier calcul,
    /// ou si le temps n'a pas bougé ; bornée à une seconde). Propre au nœud : un nœud évalué
    /// une image sur deux (aperçu animé) reçoit le temps écoulé depuis son propre dernier calcul. Exposée aux shaders dans `u.globales.w`. Voir `docs/ajouter-un-noeud.md`.
    pub dt: f32,
    /// Texture de sortie du nœud (nœuds Texture seulement), déjà à la résolution et au
    /// format résolus pour ce nœud.
    pub sortie: Option<&'a TextureNoeud>,
    /// Résolution du projet.
    pub resolution_projet: [u32; 2],
    /// Dossier du fichier projet (base des chemins relatifs), s'il est connu.
    pub dossier_projet: Option<&'a std::path::Path>,
    /// État Ableton de l'image (Projekt Link), `None` sans Projekt Link (headless, tests) :
    /// les nœuds `ableton.*` rendent alors des valeurs neutres.
    pub ableton: Option<&'a projekt_link::LinkSnapshot>,
    pub(crate) entrees: &'a BTreeMap<String, Entree>,
    pub(crate) etats: &'a BTreeMap<NodeId, crate::EtatNoeud>,
    pub(crate) en_attente: &'a HashSet<NodeId>,
    pub(crate) ressources: &'a mut Ressources,
}

impl<'a> Contexte<'a> {
    /// Ce qui arrive sur l'entrée `port`, si elle est reliée.
    pub fn entree(&self, port: &str) -> Option<&Entree> {
        self.entrees.get(port)
    }

    /// Texture reçue sur l'entrée `port`.
    pub fn texture(&self, port: &str) -> Option<&TextureNoeud> {
        self.entrees.get(port)?.texture.as_ref()
    }

    /// Vue de la texture reçue sur `port`, ou une texture vide (1x1 transparente) si
    /// l'entrée n'est pas reliée : pratique pour les entrées optionnelles.
    pub fn vue_ou_vide(&self, port: &str) -> wgpu::TextureView {
        self.texture(port).map_or_else(|| self.ressources.vide.clone(), |t| t.vue.clone())
    }

    /// Texture que le nœud `id` avait à la fin de l'image précédente, si `id` n'a pas encore
    /// été évalué pendant cette image (nœud situé en aval, ou sans lien avec ce nœud). `None`
    /// si `id` est déjà évalué (sa texture est alors celle de l'image courante), absent de
    /// l'évaluation, ou sans image. Sert à la rétroaction : lire l'image n-1 d'un nœud aval
    /// sans créer de cycle dans le graphe.
    pub fn texture_precedente(&self, id: NodeId) -> Option<&TextureNoeud> {
        if !self.en_attente(id) {
            return None;
        }
        crate::texture_de(self.etats, id)
    }

    /// Vrai si `id` fait partie de l'évaluation en cours et n'a pas encore été évalué pendant
    /// cette image (il le sera après ce nœud).
    pub fn en_attente(&self, id: NodeId) -> bool {
        id != self.noeud && self.en_attente.contains(&id)
    }

    /// Texture actuelle du nœud `id` s'il a déjà été évalué (image courante ou plus ancienne).
    pub fn texture_du_noeud(&self, id: NodeId) -> Option<&TextureNoeud> {
        if id == self.noeud {
            return None;
        }
        crate::texture_de(self.etats, id)
    }

    /// Géométrie reçue sur l'entrée `port` (partagée : comparer par `Rc::ptr_eq` pour savoir si
    /// elle a changé).
    pub fn geometrie(&self, port: &str) -> Option<&Rc<Geometrie>> {
        self.entrees.get(port)?.geometrie.as_ref()
    }

    /// Valeur reçue sur l'entrée `port` : premier canal du nœud amont.
    pub fn valeur(&self, port: &str) -> Option<f32> {
        self.entrees.get(port)?.valeur
    }

    /// Canaux nommés reçus sur l'entrée `port` (vide si l'entrée n'est pas reliée).
    pub fn canaux(&self, port: &str) -> &[(String, f32)] {
        self.entrees.get(port).map_or(&[], |e| e.canaux.as_slice())
    }

    /// Valeur du canal `nom` reçu sur l'entrée `port`, si elle existe.
    pub fn canal(&self, port: &str, nom: &str) -> Option<f32> {
        self.canaux(port).iter().find(|(n, _)| n == nom).map(|(_, v)| *v)
    }

    /// Texture de sortie ; erreur lisible si le nœud n'en a pas (pas de sortie Texture).
    pub fn texture_sortie(&self) -> Result<&'a TextureNoeud, String> {
        self.sortie.ok_or_else(|| "ce nœud n'a pas de sortie Texture".to_string())
    }

    /// Format wgpu de la sortie (celui à donner aux pipelines qui y dessinent).
    pub fn format_sortie(&self) -> wgpu::TextureFormat {
        self.sortie.map_or(wgpu::TextureFormat::Rgba16Float, |s| format_wgpu(s.format))
    }

    pub fn sampler(&self) -> &wgpu::Sampler {
        &self.ressources.sampler
    }

    /// Pipeline plein écran mis en cache sous `cle` (pour le format de sortie du nœud) :
    /// compilé une seule fois par format, partagé entre tous les nœuds. `source` n'est
    /// appelée qu'à la première demande ; une erreur de compilation est mise en cache aussi.
    pub fn pipeline(
        &mut self,
        cle: &str,
        entrees: &[&str],
        source: impl FnOnce() -> String,
    ) -> Result<Rc<PipelinePleinEcran>, String> {
        let format = self.format_sortie();
        let device = self.device;
        self.ressources
            .pipelines
            .entry((cle.to_string(), format))
            .or_insert_with(|| PipelinePleinEcran::compiler(device, cle, &source(), entrees.len(), format).map(Rc::new))
            .clone()
    }

    /// Efface `cible` avec une couleur (RGBA linéaire).
    pub fn effacer(&mut self, cible: &wgpu::TextureView, c: [f32; 4]) {
        let couleur = wgpu::Color { r: c[0] as f64, g: c[1] as f64, b: c[2] as f64, a: c[3] as f64 };
        crate::plein_ecran::passe(self.encodeur, cible, couleur, None);
    }

    /// Dessine un triangle plein écran dans `cible` avec `pipeline`, les uniformes donnés
    /// (`u` en WGSL) et les textures liées dans l'ordre des entrées du pipeline. Plusieurs
    /// appels dans la même évaluation sont possibles (opérateurs à plusieurs passes).
    pub fn dessiner(
        &mut self,
        pipeline: &PipelinePleinEcran,
        cible: &wgpu::TextureView,
        uniformes: &Uniformes,
        textures: &[&wgpu::TextureView],
    ) {
        pipeline.dessiner(self.device, self.encodeur, &self.ressources.sampler, cible, uniformes, textures);
    }

    /// Pipeline compute mis en cache sous `cle` : compilé à la première demande (`source` n'est
    /// appelée que alors), partagé entre les nœuds, erreur de compilation comprise. Les
    /// ressources sont dans le groupe 0, au binding égal à leur position dans `types`.
    /// Une clé qui dépend du code utilisateur doit en contenir une empreinte.
    pub fn pipeline_compute(
        &mut self,
        cle: &str,
        entree: &str,
        types: &[TypeLiaison],
        source: impl FnOnce() -> String,
    ) -> Result<Rc<PipelineCompute>, String> {
        let device = self.device;
        self.ressources
            .pipelines_compute
            .entry(cle.to_string())
            .or_insert_with(|| PipelineCompute::compiler(device, cle, &source(), entree, types).map(Rc::new))
            .clone()
    }

    /// Encode une passe compute de `groupes` groupes de travail.
    pub fn calculer(&mut self, pipeline: &PipelineCompute, liaisons: &[Liaison<'_>], groupes: [u32; 3]) {
        pipeline.executer(self.device, self.encodeur, liaisons, groupes);
    }

    /// Pipeline de rendu 3D mis en cache sous `cle` (et le format de `config`).
    pub fn pipeline_3d(
        &mut self,
        cle: &str,
        config: &ConfigRendu3d,
        source: impl FnOnce() -> String,
    ) -> Result<Rc<PipelineRendu3d>, String> {
        let device = self.device;
        self.ressources
            .pipelines_3d
            .entry((cle.to_string(), config.format))
            .or_insert_with(|| PipelineRendu3d::compiler(device, cle, &source(), config).map(Rc::new))
            .clone()
    }

    /// Encode une passe de rendu 3D (voir [`PipelineRendu3d::dessiner`]).
    pub fn dessiner_3d(
        &mut self,
        pipeline: &PipelineRendu3d,
        cible: &Cible3d<'_>,
        liaisons: &[Liaison<'_>],
        dessin: &Dessin<'_>,
    ) {
        pipeline.dessiner(self.device, self.encodeur, cible, liaisons, dessin);
    }

    /// Crée une texture de travail (passes intermédiaires, image précédente...), utilisable
    /// comme cible et comme entrée de shader. À garder dans l'état de l'opérateur.
    pub fn creer_texture(&self, largeur: u32, hauteur: u32, format: FormatTexture) -> TextureNoeud {
        crate::creer_texture(self.device, largeur, hauteur, format, "projekt.travail")
    }
}
