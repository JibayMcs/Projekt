//! Évaluation du graphe et rendu wgpu de Projekt.
//!
//! [`Engine`] évalue un [`Graph`] image par image : les nœuds nécessaires aux sorties
//! demandées sont calculés dans l'ordre topologique, et seuls ceux dont les paramètres, les
//! entrées ou la résolution ont changé (ou qui dépendent du temps) sont recalculés.
//!
//! Le moteur ne connaît aucun type de nœud : chacun a son [`Operateur`], déclaré par
//! [`operateur!`] (ou [`plein_ecran!`]) dans un fichier de `src/operateurs/` et créé une
//! fois par nœud. Chaque nœud Texture possède une texture à sa résolution et à son format
//! (voir `projekt_graph::resolution`), tirée d'un pool et conservée tant qu'il n'est pas
//! sale. Une erreur d'opérateur (shader invalide...) n'arrête jamais le rendu : elle est
//! portée par le nœud, qui garde sa dernière image valide.

pub mod fichiers;
mod ableton;
mod compute;
mod etat_gpu;
pub mod geometrie;
mod headless;
mod mesure_gpu;
mod liaisons;
pub mod materiau;
mod rendu3d;
mod operateur;
mod plein_ecran;

// Fichiers de `src/operateurs/` : un module par fichier, découverts par build.rs.
mod operateurs {
    include!(concat!(env!("OUT_DIR"), "/operateurs.rs"));
}

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use projekt_graph::{FormatTexture, Graph, GraphError, NodeId, ParamValue, SortieTexture, registry};

/// État Ableton de l'image (Projekt Link) : une copie figée, voir [`Engine::set_ableton`].
pub use projekt_link::{LinkSnapshot, LinkState};

pub use geometrie::{Geometrie, Instance, Maillage, Sommet};
pub use materiau::{GenreLumiere, Lumiere, Materiau};
pub use headless::{Headless, VARIABLE_BACKEND, backends, backends_depuis, creer_headless};
pub use operateur::{
    Contexte, Entree, FabriqueOperateur, Operateur, Params, Resultat, TextureNoeud, creer_par_defaut, fabrique,
    fabriques, format_wgpu,
};
pub use plein_ecran::{OperateurPleinEcran, PipelinePleinEcran, PleinEcran, Uniformes, entete};

/// Réexporté pour [`operateur!`] : les crates qui déclarent des opérateurs n'en dépendent pas.
#[doc(hidden)]
pub use inventory;

pub use compute::PipelineCompute;
pub use etat_gpu::{EtatGpu, FORMAT_PROFONDEUR, TamponProfondeur, TextureHistorique};
pub use liaisons::{Liaison, TypeLiaison};
pub use rendu3d::{Camera, Cible3d, ConfigRendu3d, Dessin, DispositionSommets, Mat4, PasseScene, PipelineRendu3d, identite, multiplier};

use operateur::Ressources;
pub use mesure_gpu::{ImageMesuree, MODE_PASSE, MesureGpu, MesuresImage, fonctionnalites_mesure};

/// Erreur du moteur (le rendu d'un shader invalide n'en est pas une : voir [`Engine::erreur`]).
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("graphe invalide : {0}")]
    Graphe(#[from] GraphError),
    #[error("aucun adaptateur GPU disponible : {0}")]
    Adaptateur(String),
    #[error("création du périphérique GPU impossible : {0}")]
    Peripherique(String),
    #[error("le nœud {0:?} n'a pas de texture (pas encore évalué, ou pas un nœud Texture)")]
    PasDeTexture(NodeId),
    #[error("lecture GPU impossible : {0}")]
    Lecture(String),
}

/// Ce qu'une évaluation a fait.
#[derive(Debug, Clone, Default)]
pub struct EvalReport {
    /// Nœuds recalculés pendant cette évaluation, dans l'ordre d'exécution.
    pub recalcules: Vec<NodeId>,
    /// Nœuds évalués mais réutilisés tels quels.
    pub reutilises: Vec<NodeId>,
}

struct EtatNoeud {
    kind: String,
    /// Instance d'opérateur propre au nœud (`None` si aucun opérateur pour ce type).
    operateur: Option<Box<dyn Operateur>>,
    evalue: bool,
    signature: u64,
    temps: f32,
    /// Incrémenté à chaque nouveau résultat : les dépendants s'en servent pour détecter un changement.
    version: u64,
    /// Résolution et format résolus de la sortie (nœuds Texture).
    spec: Option<SortieTexture>,
    texture: Option<TextureNoeud>,
    /// Textures des sorties secondaires de l'opérateur, par port (voir [`Operateur::textures_secondaires`]).
    extras: BTreeMap<String, TextureNoeud>,
    /// La texture contient une image produite (sinon elle est effacée en fin d'évaluation).
    image_valide: bool,
    /// Canaux nommés produits (un seul canal `valeur` pour `valeur.lfo`).
    canaux: Vec<(String, f32)>,
    /// Géométrie produite (nœuds Geometrie), partagée avec les nœuds en aval.
    geometrie: Option<Rc<Geometrie>>,
    /// Nœud dont la texture est relayée ([`Resultat::Relais`]).
    source: Option<NodeId>,
    erreur: Option<String>,
    /// Texte d'information de l'opérateur (accélérateur, résolution, cadence...).
    info: Option<String>,
    /// Avertissement non bloquant (canal d'une liaison introuvable...).
    avertissement: Option<String>,
    /// Niveau capté avant gain (voir [`Operateur::niveau_capte`]).
    niveau_capte: Option<f32>,
    /// Valeurs courantes des paramètres liés à un canal.
    resolus: BTreeMap<String, ParamValue>,
    duree: Option<Duration>,
    /// Pas de temps (`Contexte::dt`) transmis au dernier calcul.
    dt: f32,
    /// Dernier temps GPU mesuré du nœud, au dernier recalcul mesuré (requêtes de temps), voir
    /// [`Engine::cout_gpu`]. Effacé quand le nœud n'est plus évalué.
    gpu: Option<Duration>,
}

impl EtatNoeud {
    fn new(kind: &str, device: &wgpu::Device) -> Self {
        let operateur = fabrique(kind).map(|f| {
            let mut op = (f.creer)();
            op.preparer(device);
            op
        });
        Self {
            kind: kind.to_string(),
            operateur,
            evalue: false,
            signature: 0,
            temps: 0.0,
            version: 0,
            spec: None,
            texture: None,
            extras: BTreeMap::new(),
            image_valide: false,
            canaux: Vec::new(),
            geometrie: None,
            source: None,
            erreur: None,
            info: None,
            avertissement: None,
            niveau_capte: None,
            resolus: BTreeMap::new(),
            duree: None,
            dt: 0.0,
            gpu: None,
        }
    }
}

/// Clé du pool de textures : résolution et format.
type ClePool = (u32, u32, FormatTexture);

/// Usages d'une texture de nœud : lecture par shader, cible de rendu, copie. `STORAGE_BINDING`
/// n'est ajouté que si wgpu garantit l'écriture par stockage pour ce format (table
/// `guaranteed_format_features`, valable sur tout appareil) : sinon la création échouerait.
pub(crate) fn usages_noeud(format: FormatTexture) -> wgpu::TextureUsages {
    let base = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
    let stockage = format_wgpu(format)
        .guaranteed_format_features(wgpu::Features::empty())
        .allowed_usages
        .contains(wgpu::TextureUsages::STORAGE_BINDING);
    if stockage { base | wgpu::TextureUsages::STORAGE_BINDING } else { base }
}

/// Crée une texture de nœud (cible de rendu, lisible par les shaders et copiable).
pub(crate) fn creer_texture(
    device: &wgpu::Device,
    largeur: u32,
    hauteur: u32,
    format: FormatTexture,
    label: &str,
) -> TextureNoeud {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: largeur.max(1), height: hauteur.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: format_wgpu(format),
        usage: usages_noeud(format),
        view_formats: &[],
    });
    let vue = texture.create_view(&Default::default());
    TextureNoeud { texture, vue, largeur: largeur.max(1), hauteur: hauteur.max(1), format }
}

/// Texture d'un nœud évalué, en suivant les relais jusqu'à la source.
fn texture_de(etats: &BTreeMap<NodeId, EtatNoeud>, node: NodeId) -> Option<&TextureNoeud> {
    let etat = etats.get(&node)?;
    match etat.source {
        Some(s) => texture_de(etats, s),
        None => etat.texture.as_ref().filter(|_| etat.evalue),
    }
}

/// Moteur de rendu : possède (ou partage) un device wgpu et l'état d'évaluation.
pub struct Engine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// Résolution du projet imposée (à la place de celle du graphe), voir [`Engine::set_resolution`].
    resolution_forcee: Option<[u32; 2]>,
    /// Résolution du projet de la dernière évaluation.
    resolution: [u32; 2],
    pool: HashMap<ClePool, Vec<TextureNoeud>>,
    textures_creees: usize,
    etats: BTreeMap<NodeId, EtatNoeud>,
    ressources: Ressources,
    /// Dossier du fichier projet : base des chemins relatifs (images, vidéos).
    dossier_projet: Option<PathBuf>,
    /// État Ableton lu par les nœuds `ableton.*` (`None` : valeurs neutres).
    ableton: Option<LinkSnapshot>,
    /// Vrai depuis le dernier [`Engine::set_ableton`] : les nœuds temporels sont recalculés même
    /// si le temps n'a pas changé.
    ableton_modifie: bool,
    /// Requêtes de temps GPU (`None` : le périphérique n'a pas `TIMESTAMP_QUERY`).
    mesure: Option<MesureGpu>,
    /// Dernières mesures GPU relues (nœuds, aperçus), voir [`TempsGpu`].
    gpu: TempsGpu,
    /// Instants des dernières images de sortie réellement nouvelles (voir [`Engine::cadence_sortie`]).
    images_sortie: std::collections::VecDeque<Instant>,
}

/// Dernières mesures GPU relues. Les nœuds et la réduction des aperçus sont mesurés sur des
/// encodeurs distincts : les deux valeurs peuvent venir d'images différentes.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct TempsGpu {
    /// Temps GPU des nœuds de la dernière image où au moins un nœud a été recalculé.
    noeuds: Option<Duration>,
    /// Temps GPU de la dernière réduction des aperçus mesurée.
    apercus: Option<Duration>,
    /// Vrai si la dernière image de nœuds relue a recalculé au moins un nœud (`noeuds` est son
    /// coût) ; faux si elle a tout réutilisé ou si aucune n'a encore été relue.
    courant: bool,
}

impl TempsGpu {
    fn integrer(&mut self, m: &MesuresImage) {
        if m.apercus {
            self.apercus = Some(m.total);
        } else if m.noeuds.is_empty() {
            // Image entièrement réutilisée : rien de mesuré, on garde la dernière valeur.
            self.courant = false;
        } else {
            self.noeuds = Some(m.total);
            self.courant = true;
        }
    }

    /// Nœuds plus aperçus, `None` tant que rien n'a été mesuré.
    fn image(&self) -> Option<Duration> {
        match (self.noeuds, self.apercus) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or_default() + b.unwrap_or_default()),
        }
    }
}

impl Engine {
    /// Moteur sur un device et une queue fournis par l'appelant (partagés avec l'interface).
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let ressources = Ressources::new(&device);
        let mesure = MesureGpu::new(&device, &queue);
        Self {
            device,
            queue,
            resolution_forcee: None,
            resolution: projekt_graph::resolution::RESOLUTION_PROJET_DEFAUT,
            pool: HashMap::new(),
            textures_creees: 0,
            etats: BTreeMap::new(),
            ressources,
            dossier_projet: None,
            ableton: None,
            ableton_modifie: false,
            mesure,
            gpu: TempsGpu::default(),
            images_sortie: std::collections::VecDeque::new(),
        }
    }

    /// Moteur autonome avec son propre adaptateur (tests, export hors ligne), créé par
    /// [`creer_headless`] : même backend que la CLI (`PROJEKT_BACKEND`).
    pub fn new_headless() -> Result<Self, EngineError> {
        let h = creer_headless()?;
        Ok(Self::new(h.device, h.queue))
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Résolution du projet utilisée par la dernière évaluation (celle du graphe, ou celle
    /// imposée par [`Engine::set_resolution`]).
    pub fn resolution(&self) -> (u32, u32) {
        (self.resolution[0], self.resolution[1])
    }

    /// Impose la résolution du projet, à la place de celle du graphe (tests, export). Les
    /// nœuds dont la résolution en dépend sont recalculés à la prochaine évaluation.
    pub fn set_resolution(&mut self, largeur: u32, hauteur: u32) {
        let r = [largeur.max(1), hauteur.max(1)];
        self.resolution_forcee = Some(r);
        self.resolution = r;
    }

    /// Revient à la résolution du projet portée par le graphe.
    pub fn resolution_du_graphe(&mut self) {
        self.resolution_forcee = None;
    }

    /// Dossier du fichier projet : les chemins relatifs des nœuds image et vidéo s'y lisent.
    /// Les nœuds sont recalculés si le dossier change.
    pub fn set_dossier_projet(&mut self, dossier: Option<&Path>) {
        if self.dossier_projet.as_deref() != dossier {
            self.dossier_projet = dossier.map(Path::to_path_buf);
        }
    }

    pub fn dossier_projet(&self) -> Option<&Path> {
        self.dossier_projet.as_deref()
    }

    /// Information affichable sur le nœud (accélérateur, résolution, cadence d'une vidéo...).
    pub fn info(&self, node: NodeId) -> Option<&str> {
        self.etats.get(&node)?.info.as_deref()
    }

    /// Nombre de textures de nœud créées depuis le début (pour vérifier la réutilisation).
    pub fn textures_creees(&self) -> usize {
        self.textures_creees
    }

    /// Textures libres dans le pool (toutes résolutions et formats confondus).
    pub fn textures_libres(&self) -> usize {
        self.pool.values().map(Vec::len).sum()
    }

    /// Texture de sortie d'un nœud, en suivant les relais (`sortie.ecran`) jusqu'à la source.
    fn texture_noeud(&self, node: NodeId) -> Option<&TextureNoeud> {
        texture_de(&self.etats, node)
    }

    /// Texture d'une sortie secondaire d'un nœud (ex. « mouvement » de `texture.video`), si
    /// l'opérateur en a produit une ; pour la sortie principale, c'est la texture du nœud.
    pub fn texture_port(&self, node: NodeId, port: &str) -> Option<&TextureNoeud> {
        let etat = self.etats.get(&node)?;
        if let Some(t) = etat.extras.get(port) {
            return Some(t);
        }
        // Une sortie secondaire que l'opérateur n'a pas (encore) produite n'a pas de texture :
        // elle ne doit pas retomber sur l'image principale.
        let principale = registry().get(&etat.kind).and_then(|d| d.sorties.first()).is_none_or(|p| p.nom == port);
        if principale { self.texture_noeud(node) } else { None }
    }

    pub fn texture_view(&self, node: NodeId) -> Option<&wgpu::TextureView> {
        self.texture_noeud(node).map(|t| &t.vue)
    }

    pub fn texture(&self, node: NodeId) -> Option<&wgpu::Texture> {
        self.texture_noeud(node).map(|t| &t.texture)
    }

    /// Taille (largeur, hauteur) de la texture d'un nœud.
    pub fn taille(&self, node: NodeId) -> Option<(u32, u32)> {
        self.texture_noeud(node).map(|t| (t.largeur, t.hauteur))
    }

    /// Format de la texture d'un nœud.
    pub fn format(&self, node: NodeId) -> Option<FormatTexture> {
        self.texture_noeud(node).map(|t| t.format)
    }

    /// Dernière erreur du nœud (compilation du shader, entrée manquante...), ou `None`.
    pub fn erreur(&self, node: NodeId) -> Option<&str> {
        self.etats.get(&node)?.erreur.as_deref()
    }

    /// Nœuds sans erreur dont l'opérateur attend encore une donnée externe (première image
    /// d'une vidéo, voir [`operateur::Operateur::pret`]).
    pub fn en_attente_de_donnees(&self) -> Vec<NodeId> {
        self.etats
            .iter()
            .filter(|(_, e)| e.erreur.is_none() && e.operateur.as_ref().is_some_and(|o| !o.pret()))
            .map(|(id, _)| *id)
            .collect()
    }

    /// Avertissement non bloquant du nœud (canal d'une liaison introuvable : le paramètre
    /// garde alors sa valeur de base), ou `None`.
    pub fn avertissement(&self, node: NodeId) -> Option<&str> {
        self.etats.get(&node)?.avertissement.as_deref()
    }

    /// Niveau RMS capté avant gain par un nœud d'analyse audio : `None` si le nœud ne capte pas de
    /// périphérique ouvert (source fichier, entrée absente ou en cours d'ouverture).
    pub fn niveau_capte(&self, node: NodeId) -> Option<f32> {
        self.etats.get(&node)?.niveau_capte
    }

    /// Valeur courante d'un paramètre lié à un canal, telle que le dernier calcul l'a utilisée
    /// (`None` si le paramètre n'est pas lié, ou son canal absent).
    pub fn valeur_liee(&self, node: NodeId, param: &str) -> Option<&ParamValue> {
        self.etats.get(&node)?.resolus.get(param)
    }

    /// Durée CPU du dernier recalcul du nœud (encodage et soumission).
    pub fn temps_calcul(&self, node: NodeId) -> Option<Duration> {
        self.etats.get(&node)?.duree
    }

    /// Pas de temps transmis au dernier calcul du nœud : le temps écoulé depuis son calcul
    /// précédent (voir [`Contexte::dt`]).
    pub fn dt(&self, node: NodeId) -> Option<f32> {
        self.etats.get(&node).map(|e| e.dt)
    }

    /// Vrai si les temps GPU sont mesurés (le périphérique a `TIMESTAMP_QUERY`).
    pub fn mesure_gpu_disponible(&self) -> bool {
        self.mesure.is_some()
    }

    /// Description du mode de mesure GPU (pour l'interface et le MCP).
    pub fn mode_mesure_gpu(&self) -> &'static str {
        self.mesure.as_ref().map_or("indisponible (requêtes de temps non gérées par le GPU)", MesureGpu::mode)
    }

    /// Relectures GPU échouées depuis le lancement (la mesure continue sur les tampons libérés).
    pub fn echecs_mesure_gpu(&self) -> u32 {
        self.mesure.as_ref().map_or(0, MesureGpu::echecs)
    }

    /// Temps GPU des nœuds recalculés de la dernière image qui en a recalculé, plus la dernière
    /// réduction des aperçus (lecture différée de une à deux images). Une image entièrement
    /// réutilisée ne change pas la valeur. La présentation egui n'est pas comptée.
    pub fn gpu_image(&self) -> Option<Duration> {
        self.gpu.image()
    }

    /// Vrai si [`Engine::gpu_image`] vient de la dernière image mesurée : faux quand cette image
    /// a été entièrement réutilisée (pause, scène statique), la valeur affichée est alors une
    /// mesure ancienne.
    pub fn gpu_image_courante(&self) -> bool {
        self.gpu.courant
    }

    /// Commence la mesure GPU de la réduction des aperçus sur son propre encodeur.
    pub fn commencer_mesure_apercus(&mut self, encodeur: &mut wgpu::CommandEncoder) -> Option<mesure_gpu::ImageMesuree> {
        self.mesure.as_mut().and_then(|m| m.commencer_apercus(encodeur))
    }

    /// Termine l'encodage de la mesure des aperçus (avant `finish()`).
    pub fn terminer_mesure_apercus(&mut self, image: &mesure_gpu::ImageMesuree, encodeur: &mut wgpu::CommandEncoder) {
        if let Some(m) = self.mesure.as_mut() {
            m.fin_apercus(image, encodeur);
            m.terminer(image, encodeur);
        }
    }

    /// Demande la relecture de la mesure des aperçus (après `submit`).
    pub fn soumis_mesure_apercus(&mut self, image: mesure_gpu::ImageMesuree) {
        if let Some(m) = self.mesure.as_mut() {
            m.apres_soumission(image);
        }
    }

    /// Cadence réelle de la sortie (images par seconde) : nombre de nouvelles images produites par
    /// les nœuds `sortie.ecran` pendant la dernière seconde. Distincte de la cadence de l'interface :
    /// une sortie qui ne change pas ne produit pas de nouvelle image.
    pub fn cadence_sortie(&self) -> f32 {
        let maintenant = Instant::now();
        self.images_sortie.iter().filter(|t| maintenant.duration_since(**t) < Duration::from_secs(1)).count() as f32
    }

    /// Dernier temps GPU mesuré d'un nœud (mis à jour à chaque recalcul mesuré du nœud ; effacé
    /// quand le nœud n'est plus évalué).
    pub fn cout_gpu(&self, node: NodeId) -> Option<Duration> {
        self.etats.get(&node)?.gpu
    }

    /// Coûts GPU mesurés de tous les nœuds, du plus lourd au plus léger.
    pub fn couts_gpu(&self) -> Vec<(NodeId, Duration)> {
        let mut v: Vec<(NodeId, Duration)> = self.etats.iter().filter_map(|(id, e)| Some((*id, e.gpu?))).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v
    }

    /// Relit sans attendre les mesures GPU terminées et les range dans les états des nœuds.
    pub fn relever_gpu(&mut self) {
        let Some(mesure) = self.mesure.as_mut() else { return };
        let mesures = mesure.relever(&self.device);
        self.ranger_mesures_gpu(mesures);
    }

    /// Range des mesures relues : totaux de l'image et des aperçus, temps de chaque nœud.
    fn ranger_mesures_gpu(&mut self, mesures: Vec<MesuresImage>) {
        for m in mesures {
            self.gpu.integrer(&m);
            for (id, d) in m.noeuds {
                if let Some(e) = self.etats.get_mut(&id) {
                    e.gpu = Some(d);
                }
            }
        }
    }

    /// Valeur scalaire d'un nœud Valeur (ex. `valeur.lfo`) : premier canal du nœud.
    pub fn valeur(&self, node: NodeId) -> Option<f32> {
        self.canaux(node).first().map(|(_, v)| *v)
    }

    /// Géométrie produite par un nœud Geometrie (`None` s'il n'en a pas encore produit).
    pub fn geometrie(&self, node: NodeId) -> Option<&Rc<Geometrie>> {
        self.etats.get(&node)?.geometrie.as_ref()
    }

    /// Canaux nommés d'un nœud Canaux (vide si le nœud n'en produit pas ou n'est pas évalué).
    pub fn canaux(&self, node: NodeId) -> &[(String, f32)] {
        self.etats.get(&node).map_or(&[], |e| e.canaux.as_slice())
    }

    fn prendre_texture(&mut self, s: SortieTexture) -> TextureNoeud {
        if let Some(t) = self.pool.get_mut(&(s.largeur, s.hauteur, s.format)).and_then(Vec::pop) {
            return t;
        }
        self.textures_creees += 1;
        creer_texture(&self.device, s.largeur, s.hauteur, s.format, "projekt.noeud")
    }

    fn rendre_texture(&mut self, t: TextureNoeud) {
        self.pool.entry((t.largeur, t.hauteur, t.format)).or_default().push(t);
    }

    /// Fournit l'état Ableton de l'image suivante (`None` : les nœuds `ableton.*` rendent des
    /// valeurs neutres). L'application le renouvelle à chaque image ; le headless et les tests
    /// y injectent un état simulé (voir `LinkState::apply`).
    pub fn set_ableton(&mut self, etat: Option<LinkSnapshot>) {
        self.ableton = etat;
        self.ableton_modifie = true;
    }

    /// Envoie une commande à l'opérateur d'un nœud déjà évalué (`lecture`, `pause`, `aller_a`
    /// pour `audio.lecteur`, avec la valeur en secondes). C'est l'API de l'interface et du MCP.
    pub fn commande(&mut self, node: NodeId, nom: &str, valeur: f32) -> Result<(), String> {
        let op = self.etats.get_mut(&node).and_then(|e| e.operateur.as_mut());
        op.ok_or_else(|| "nœud non évalué ou sans opérateur".to_string())?.commande(nom, valeur)
    }

    /// Dernier état Ableton fourni, s'il y en a un.
    pub fn ableton(&self) -> Option<&LinkSnapshot> {
        self.ableton.as_ref()
    }

    /// Évalue les nœuds nécessaires aux `sorties` pour l'instant `temps` (secondes).
    pub fn evaluate(&mut self, graph: &Graph, temps: f32, sorties: &[NodeId]) -> Result<EvalReport, EngineError> {
        let ordre = graph.evaluation_order(sorties)?;
        // Un nœud qui n'est plus évalué n'a plus de coût GPU courant : son dernier coût est effacé.
        let evalues: HashSet<NodeId> = ordre.iter().copied().collect();
        for (id, e) in self.etats.iter_mut() {
            if !evalues.contains(id) {
                e.gpu = None;
            }
        }
        let projet = self.resolution_forcee.unwrap_or(graph.resolution());
        self.resolution = projet;
        let ableton_modifie = std::mem::take(&mut self.ableton_modifie);

        // Nœuds disparus du graphe (ou changés de type) : leur texture retourne au pool.
        let a_retirer: Vec<NodeId> = self
            .etats
            .iter()
            .filter(|(id, e)| graph.node(**id).is_none_or(|n| n.kind != e.kind))
            .map(|(id, _)| *id)
            .collect();
        for id in a_retirer {
            if let Some(e) = self.etats.remove(&id)
                && let Some(t) = e.texture
            {
                self.rendre_texture(t);
            }
        }

        // Nœuds de l'ordre pas encore traités pendant cette image (voir `Contexte::texture_precedente`).
        let mut en_attente: HashSet<NodeId> = ordre.iter().copied().collect();
        let mut rapport = EvalReport::default();
        let mut encodeur =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("projekt.image") });
        self.relever_gpu();
        // Mesure GPU commencée au premier nœud recalculé seulement : une image entièrement
        // réutilisée ne pose aucun marqueur et ne soumet rien.
        let mut image_gpu = None;
        let mut mesure_commencee = false;

        for id in ordre {
            en_attente.remove(&id);
            let noeud = graph.node(id).expect("nœud de l'ordre topologique");
            let def = registry().get(&noeud.kind);
            // Paramètres liés : valeur du canal source (échelle, décalage, plage), sinon base.
            let mut resolus: BTreeMap<String, ParamValue> = BTreeMap::new();
            let mut avertissements: Vec<String> = Vec::new();
            for (param, l) in &noeud.liaisons {
                let Some(base) = noeud.params.get(param).cloned().or_else(|| {
                    def.and_then(|k| k.parametre(param)).map(|p| p.defaut.clone())
                }) else {
                    continue;
                };
                let canal = self
                    .etats
                    .get(&l.source)
                    .and_then(|e| e.canaux.iter().find(|(n, _)| *n == l.canal))
                    .map(|(_, v)| *v);
                match canal {
                    Some(v) => {
                        let pd = def.and_then(|k| k.parametre(param));
                        resolus.insert(param.clone(), valeur_liee(&base, l.appliquer(v), pd));
                    }
                    None => avertissements.push(format!(
                        "paramètre « {param} » : canal « {} » introuvable sur le nœud {}, valeur de base utilisée",
                        l.canal, l.source.0
                    )),
                }
            }
            let avertissement = (!avertissements.is_empty()).then(|| avertissements.join(" ; "));
            let params = Params::new(noeud, def).avec_resolus(&resolus);
            // Entrées du graphe aplati : les ports de composant traversés, sans copie.
            let ports: BTreeMap<String, projekt_graph::PortRef> = graph.entrees_effectives_ports(id);
            let liens: BTreeMap<String, NodeId> = ports.iter().map(|(k, p)| (k.clone(), p.node)).collect();
            let spec = graph.resoudre_sortie_texture(id, projet, |a| self.etats.get(&a).and_then(|e| e.spec));

            // Signature : type, paramètres, liens entrants, version de chaque amont, sortie.
            let mut h = DefaultHasher::new();
            noeud.kind.hash(&mut h);
            format!("{:?}", noeud.params).hash(&mut h);
            format!("{resolus:?}").hash(&mut h);
            for l in noeud.liaisons.values() {
                self.etats.get(&l.source).map_or(0, |e| e.version).hash(&mut h);
            }
            for (port, src) in &ports {
                port.hash(&mut h);
                src.hash(&mut h);
                self.etats.get(&src.node).map_or(0, |e| e.version).hash(&mut h);
            }
            spec.hash(&mut h);
            self.dossier_projet.hash(&mut h);
            let signature = h.finish();

            let mut etat = match self.etats.remove(&id) {
                Some(e) => e,
                None => EtatNoeud::new(&noeud.kind, &self.device),
            };
            etat.avertissement = avertissement;
            etat.resolus = resolus.clone();
            let temporel = etat.operateur.as_ref().is_some_and(|op| op.temporel(&params));
            // Un nœud qui attend une donnée externe (première image vidéo) est recalculé à chaque
            // passe, même au même instant : c'est ainsi que son décodage avance.
            let attend_donnee = etat.operateur.as_ref().is_some_and(|op| !op.pret());
            let sale = !etat.evalue
                || etat.signature != signature
                || attend_donnee
                || (temporel && (etat.temps != temps || ableton_modifie));
            if !sale {
                self.etats.insert(id, etat);
                rapport.reutilises.push(id);
                continue;
            }

            if !mesure_commencee {
                mesure_commencee = true;
                image_gpu = self.mesure.as_mut().and_then(|m| m.commencer(&mut encodeur));
            }
            // Pas de temps propre au nœud : le temps écoulé depuis son dernier calcul (et non
            // depuis la dernière évaluation globale), pour qu'un nœud évalué moins souvent (aperçu
            // animé) avance à la même vitesse qu'en sortie. Borné à une seconde : un saut de
            // temps (retour en arrière, nœud longtemps non évalué) n'est pas lu comme une longue image.
            let dt = if etat.evalue { (temps - etat.temps).clamp(0.0, 1.0) } else { 0.0 };
            etat.dt = dt;
            let debut = Instant::now();
            // Texture de sortie à la résolution et au format résolus (recyclée si elle change).
            if let Some(s) = spec
                && etat.texture.as_ref().is_none_or(|t| (t.largeur, t.hauteur, t.format) != (s.largeur, s.hauteur, s.format))
            {
                if let Some(t) = etat.texture.take() {
                    self.rendre_texture(t);
                }
                etat.texture = Some(self.prendre_texture(s));
                etat.image_valide = false;
            }
            etat.spec = spec;

            // Entrées obligatoires sans lien : tolérées à l'édition, signalées ici sur le nœud.
            let manquantes: Vec<&str> = def
                .map(|k| {
                    k.entrees
                        .iter()
                        .filter(|p| !p.optionnel && !liens.contains_key(&p.nom))
                        .map(|p| p.nom.as_str())
                        .collect()
                })
                .unwrap_or_default();

            let mut change = false;
            if !manquantes.is_empty() {
                // Comme une erreur d'opérateur : dernière image (ou dernière source relayée)
                // conservée, la sortie projecteur ne devient pas noire pendant qu'on
                // rebranche un lien en live.
                let pluriel = if manquantes.len() > 1 { "s" } else { "" };
                etat.erreur = Some(format!("entrée{pluriel} non reliée{pluriel} : {}", manquantes.join(", ")));
            } else if let Some(op) = etat.operateur.as_mut() {
                let entrees: BTreeMap<String, Entree> = ports
                    .iter()
                    .map(|(port, src)| {
                        let src_id = &src.node;
                        let entree = Entree {
                            texture: self.texture_port(*src_id, &src.port).cloned(),
                            valeur: self.etats.get(src_id).and_then(|e| e.canaux.first()).map(|(_, v)| *v),
                            canaux: self.etats.get(src_id).map_or_else(Vec::new, |e| e.canaux.clone()),
                            geometrie: self.etats.get(src_id).and_then(|e| e.geometrie.clone()),
                        };
                        (port.clone(), entree)
                    })
                    .collect();
                let mut ctx = Contexte {
                    device: &self.device,
                    queue: &self.queue,
                    encodeur: &mut encodeur,
                    noeud: id,
                    params: Params::new(noeud, def).avec_resolus(&etat.resolus),
                    temps,
                    dt,
                    sortie: etat.texture.as_ref(),
                    resolution_projet: projet,
                    dossier_projet: self.dossier_projet.as_deref(),
                    ableton: self.ableton.as_ref(),
                    entrees: &entrees,
                    etats: &self.etats,
                    en_attente: &en_attente,
                    ressources: &mut self.ressources,
                };
                match op.evaluer(&mut ctx) {
                    Ok(r) => {
                        etat.erreur = None;
                        change = true;
                        match r {
                            Resultat::Image => etat.image_valide = true,
                            Resultat::Valeur(v) => etat.canaux = vec![("valeur".to_string(), v)],
                            Resultat::Canaux(c) => etat.canaux = c,
                            Resultat::Geometrie(g) => {
                                etat.geometrie = Some(g);
                                etat.image_valide = true;
                            }
                            Resultat::Relais(port) => etat.source = liens.get(&port).copied(),
                            Resultat::Inchange => change = false,
                        }
                    }
                    Err(message) => etat.erreur = Some(message),
                }
                etat.info = op.info();
                etat.niveau_capte = op.niveau_capte();
                etat.extras = op.textures_secondaires().into_iter().collect();
            } else {
                etat.erreur = Some(format!("aucun opérateur pour le type « {} »", noeud.kind));
            }
            // Pas encore d'image valide (premier calcul en erreur, ou texture neuve) : transparente.
            if !etat.image_valide
                && let Some(t) = &etat.texture
            {
                plein_ecran::passe(&mut encodeur, &t.vue, wgpu::Color::TRANSPARENT, None);
                etat.image_valide = true;
                change = true;
            }
            if change {
                etat.version += 1;
            }
            etat.evalue = true;
            etat.signature = signature;
            etat.temps = temps;
            etat.duree = Some(debut.elapsed());
            if let (Some(m), Some(img)) = (self.mesure.as_ref(), image_gpu.as_mut()) {
                m.noeud_termine(img, &mut encodeur, id);
            }
            self.etats.insert(id, etat);
            rapport.recalcules.push(id);
        }
        if rapport.recalcules.iter().any(|id| self.etats.get(id).is_some_and(|e| e.kind == "sortie.ecran")) {
            let maintenant = Instant::now();
            self.images_sortie.push_back(maintenant);
            while self.images_sortie.front().is_some_and(|t| maintenant.duration_since(*t) > Duration::from_secs(2)) {
                self.images_sortie.pop_front();
            }
        }
        if rapport.recalcules.is_empty() {
            // Rien de recalculé : la dernière mesure GPU ne décrit plus l'image courante.
            self.gpu.courant = false;
            return Ok(rapport);
        }
        if image_gpu.is_none() {
            // Image recalculée mais non mesurée (tampons de relecture tous en vol).
            self.gpu.courant = false;
        }
        if let (Some(m), Some(img)) = (self.mesure.as_mut(), image_gpu.as_ref()) {
            m.terminer(img, &mut encodeur);
        }
        self.queue.submit(Some(encodeur.finish()));
        if let (Some(m), Some(img)) = (self.mesure.as_mut(), image_gpu) {
            m.apres_soumission(img);
        }
        Ok(rapport)
    }

    /// Lit une texture RG16Float (sortie « mouvement » de `texture.video`) : renvoie
    /// (largeur, hauteur, valeurs) avec deux flottants (x, y) par texel, ligne par ligne.
    pub fn read_rg16f(&self, node: NodeId, port: &str) -> Result<(u32, u32, Vec<f32>), EngineError> {
        let t = self.texture_port(node, port).ok_or(EngineError::PasDeTexture(node))?;
        let (l, h) = (t.largeur, t.hauteur);
        let octets_ligne = l * 4;
        let ligne_alignee = octets_ligne.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let tampon = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("projekt.lecture"),
            size: (ligne_alignee * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &tampon,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ligne_alignee), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        tampon.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| EngineError::Lecture(e.to_string()))?;
        rx.recv().map_err(|e| EngineError::Lecture(e.to_string()))?.map_err(|e| EngineError::Lecture(e.to_string()))?;
        let donnees = tampon.slice(..).get_mapped_range().map_err(|e| EngineError::Lecture(e.to_string()))?;
        let mut sortie = Vec::with_capacity((l * h * 2) as usize);
        for y in 0..h {
            let ligne = &donnees[(y * ligne_alignee) as usize..][..octets_ligne as usize];
            for c in ligne.chunks_exact(2) {
                sortie.push(f16_vers_f32(u16::from_le_bytes([c[0], c[1]])));
            }
        }
        drop(donnees);
        tampon.unmap();
        Ok((l, h, sortie))
    }

    /// Lit la texture d'un nœud sur le CPU en RGBA8. Les valeurs linéaires sont bornées à
    /// [0, 1] puis quantifiées sur 8 bits (sans conversion sRGB).
    pub fn read_rgba8(&self, node: NodeId) -> Result<image::RgbaImage, EngineError> {
        let t = self.texture_noeud(node).ok_or(EngineError::PasDeTexture(node))?;
        let (l, h) = (t.largeur, t.hauteur);
        let octets_px = match t.format {
            FormatTexture::Rgba16Float => 8,
            FormatTexture::Rgba8 => 4,
        };
        let octets_ligne = l * octets_px;
        let ligne_alignee = octets_ligne.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let tampon = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("projekt.lecture"),
            size: (ligne_alignee * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &tampon,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(ligne_alignee),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        tampon.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| EngineError::Lecture(e.to_string()))?;
        rx.recv()
            .map_err(|e| EngineError::Lecture(e.to_string()))?
            .map_err(|e| EngineError::Lecture(e.to_string()))?;
        let donnees = tampon.slice(..).get_mapped_range().map_err(|e| EngineError::Lecture(e.to_string()))?;
        let mut img = image::RgbaImage::new(l, h);
        for y in 0..h {
            let ligne = &donnees[(y * ligne_alignee) as usize..][..octets_ligne as usize];
            for x in 0..l {
                let px = &ligne[(x * octets_px) as usize..][..octets_px as usize];
                let rgba = match t.format {
                    FormatTexture::Rgba8 => [px[0], px[1], px[2], px[3]],
                    FormatTexture::Rgba16Float => {
                        let c = |i: usize| {
                            let f = f16_vers_f32(u16::from_le_bytes([px[i * 2], px[i * 2 + 1]]));
                            (f.clamp(0.0, 1.0) * 255.0).round() as u8
                        };
                        [c(0), c(1), c(2), c(3)]
                    }
                };
                img.put_pixel(x, y, image::Rgba(rgba));
            }
        }
        drop(donnees);
        tampon.unmap();
        Ok(img)
    }
}

/// Valeur de paramètre produite par une liaison : `x` sur toutes les composantes (sauf
/// l'alpha d'une couleur), au type de la base, bornée par la plage du paramètre.
fn valeur_liee(base: &ParamValue, x: f32, pd: Option<&projekt_graph::ParamDef>) -> ParamValue {
    let x = if x.is_finite() { x } else { 0.0 };
    let x = match pd {
        Some(p) => x.clamp(p.min.unwrap_or(f32::MIN), p.max.unwrap_or(f32::MAX)),
        None => x,
    };
    match base {
        ParamValue::Float(_) => ParamValue::Float(x),
        ParamValue::Int(_) => ParamValue::Int(x.round() as i32),
        ParamValue::Vec2(_) => ParamValue::Vec2([x; 2]),
        ParamValue::Vec3(_) => ParamValue::Vec3([x; 3]),
        ParamValue::Couleur(c) => ParamValue::Couleur([x, x, x, c[3]]),
        autre => autre.clone(),
    }
}

fn f16_vers_f32(bits: u16) -> f32 {
    let signe = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exposant = ((bits >> 10) & 0x1f) as i32;
    let mantisse = (bits & 0x3ff) as f32;
    match exposant {
        0 => signe * mantisse * 2f32.powi(-24),
        31 => {
            if mantisse == 0.0 {
                signe * f32::INFINITY
            } else {
                f32::NAN
            }
        }
        e => signe * (1.0 + mantisse / 1024.0) * 2f32.powi(e - 15),
    }
}

#[cfg(test)]
mod tests_temps_gpu {
    use super::*;
    use crate::tests::{ajouter, moteur};
    use projekt_graph::History;

    fn image(noeuds: &[(u64, u64)], total_ms: u64) -> MesuresImage {
        MesuresImage {
            noeuds: noeuds.iter().map(|(id, ms)| (NodeId(*id), Duration::from_millis(*ms))).collect(),
            total: Duration::from_millis(total_ms),
            apercus: false,
        }
    }

    fn apercus(total_ms: u64) -> MesuresImage {
        MesuresImage { total: Duration::from_millis(total_ms), apercus: true, ..Default::default() }
    }

    #[test]
    fn rien_de_mesure_ne_donne_aucune_valeur() {
        let t = TempsGpu::default();
        assert_eq!(t.image(), None);
        assert!(!t.courant);
    }

    #[test]
    fn l_image_additionne_noeuds_et_apercus() {
        let mut t = TempsGpu::default();
        t.integrer(&apercus(1));
        assert_eq!(t.image(), Some(Duration::from_millis(1)), "aperçus seuls");
        assert!(!t.courant, "aucune image de nœuds relue");
        t.integrer(&image(&[(1, 2), (2, 3)], 5));
        assert_eq!(t.image(), Some(Duration::from_millis(6)));
        assert!(t.courant);
    }

    #[test]
    fn une_image_reutilisee_garde_la_valeur_mais_n_est_plus_courante() {
        let mut t = TempsGpu::default();
        t.integrer(&image(&[(1, 4)], 4));
        t.integrer(&image(&[], 0));
        assert_eq!(t.image(), Some(Duration::from_millis(4)), "la dernière mesure reste affichée");
        assert!(!t.courant, "elle ne vient plus de l'image courante");
        t.integrer(&image(&[(1, 7)], 7));
        assert_eq!(t.image(), Some(Duration::from_millis(7)));
        assert!(t.courant);
    }

    /// `relever_gpu` sans requêtes de temps : on lui fournit directement des mesures relues.
    #[test]
    fn ranger_les_mesures_met_a_jour_les_noeuds_et_l_image() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let a = ajouter(&mut g, "texture.couleur");
        let b = ajouter(&mut g, "texture.couleur");
        e.evaluate(g.graph(), 0.0, &[a, b]).unwrap();
        // Mesures réelles éventuelles de cette évaluation ignorées : on part d'un état connu.
        e.gpu = TempsGpu::default();
        e.ranger_mesures_gpu(vec![image(&[(a.0, 2), (b.0, 3), (9999, 1)], 6), apercus(1)]);
        assert_eq!(e.cout_gpu(a), Some(Duration::from_millis(2)));
        assert_eq!(e.cout_gpu(b), Some(Duration::from_millis(3)));
        assert_eq!(e.cout_gpu(NodeId(9999)), None, "nœud inconnu ignoré");
        assert_eq!(e.gpu_image(), Some(Duration::from_millis(7)));
        assert!(e.gpu_image_courante());
        assert_eq!(e.couts_gpu()[0].0, b, "du plus lourd au plus léger");
        e.ranger_mesures_gpu(vec![image(&[], 0)]);
        assert_eq!(e.gpu_image(), Some(Duration::from_millis(7)));
        assert!(!e.gpu_image_courante());
        assert_eq!(e.cout_gpu(a), Some(Duration::from_millis(2)), "coût par nœud conservé");
    }
}
