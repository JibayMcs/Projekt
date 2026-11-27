//! Les outils MCP (noms anglais, descriptions en français).

use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Duration;

use base64::Engine as _;
use projekt_graph::{NodeId, registry};
use rmcp::handler::server::{router::tool::ToolRouter, wrapper::Parameters};
use rmcp::model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig};
use rmcp::schemars::{self, JsonSchema};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::canaux::produit_des_canaux;
use crate::commandes::{CommandeMcp, NoeudMcp, PortMcp, valeur_json};
use crate::serveur::Reveil;
use crate::{
    ActionTransport, DemandeApercu, DemandeCadrage, DemandeTransport, Message, Moment, Reponse, Requete,
    TAILLE_SNAPSHOT_DEFAUT, TAILLE_SNAPSHOT_MAX,
};

/// Délai laissé à l'application pour répondre (elle traite le canal à chaque image).
const DELAI_REPONSE: Duration = Duration::from_secs(20);

#[derive(Clone)]
pub struct Outils {
    tx: Sender<Message>,
    reveil: Reveil,
    tool_router: ToolRouter<Self>,
}

impl Outils {
    pub fn new(tx: Sender<Message>, reveil: Reveil) -> Self {
        Self { tx, reveil, tool_router: Self::tool_router() }
    }

    async fn demander(&self, requete: Requete) -> Result<Reponse, String> {
        let (reponse, rx) = tokio::sync::oneshot::channel();
        self.tx
            .send(Message { requete, reponse })
            .map_err(|_| "l'application Projekt n'écoute plus".to_string())?;
        // L'interface ne traite le pont que quand elle tourne : on la réveille, même réduite.
        (self.reveil)();
        match tokio::time::timeout(DELAI_REPONSE, rx).await {
            Ok(Ok(r)) => Ok(r),
            Ok(Err(_)) => Err("l'application a abandonné la requête".to_string()),
            Err(_) => Err("l'application Projekt n'a pas répondu à temps".to_string()),
        }
    }
}

fn json_ok(v: Value) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(serde_json::to_string_pretty(&v).unwrap_or_default())])
}

fn json_erreur(v: Value) -> CallToolResult {
    let mut r = json_ok(v);
    r.is_error = Some(true);
    r
}

fn texte_erreur(m: impl Into<String>) -> CallToolResult {
    json_erreur(json!({ "erreur": m.into() }))
}

fn inattendu() -> CallToolResult {
    texte_erreur("réponse inattendue de l'application")
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ApplyCommandsParams {
    /// Lot de commandes, appliquées ensemble ou pas du tout. Chaque commande a un champ `op`
    /// : ajouter_noeud, supprimer_noeud, relier, delier, regler_parametre, lier_modulation,
    /// delier_modulation, deplacer_noeud, renommer_noeud, ranger_noeuds.
    pub commandes: Vec<CommandeMcp>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ArrangeNodesParams {
    /// Composant dont les nœuds sont rangés (absent : la racine du projet).
    pub composant: Option<u64>,
    /// Nœuds à ranger, dans ce niveau (absent : tous les nœuds du niveau).
    pub noeuds: Option<Vec<u64>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Langage {
    Wgsl,
    Glsl,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateShaderParams {
    /// Langage du shader : `wgsl` (fonction `image(uv, t)`) ou `glsl` (fragment GLSL 450).
    pub langage: Langage,
    /// Code source du shader.
    pub code: String,
    /// Nom affiché du nœud.
    pub nom: Option<String>,
    /// Position dans l'éditeur.
    pub position: Option<[f32; 2]>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SnapshotParams {
    /// Identifiant du nœud à capturer ; absent : l'image de la sortie.
    pub noeud: Option<u64>,
    /// Plus grand côté de l'image en pixels (512 par défaut, 2048 au plus).
    pub taille_max: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct HistoriqueParams {
    /// Annule (ou rétablit) même si la modification vient de l'utilisateur, et non du MCP.
    pub force: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CanauxParams {
    /// Identifiants des nœuds Canaux à lire ; absent : tous les nœuds Canaux du projet.
    pub noeuds: Option<Vec<u64>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct EnregistrerParams {
    /// Fichier `.projekt` où enregistrer ; absent : le fichier du projet ouvert.
    pub chemin: Option<String>,
    /// Autorise à écraser un fichier existant qui n'est pas le projet ouvert (faux par défaut).
    pub ecraser: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct OuvrirParams {
    /// Fichier `.projekt` à ouvrir, à la place du projet courant (refusé si celui-ci a des
    /// modifications non enregistrées).
    pub chemin: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetPreviewModeParams {
    /// Mode d'aperçu : `tous` (tous les nœuds en temps réel), `sortie` (sorties et visionneuse
    /// seules, miniatures figées), `survol` (miniature animée au survol ou à la sélection),
    /// `fige` (aperçus figés, seules les sorties tournent). Absent : mode inchangé.
    pub mode: Option<String>,
    /// Met l'animation du projet en pause (`true`) ou la reprend (`false`). Absent : inchangé.
    pub pause: Option<bool>,
}

/// Désigne un nœud par son identifiant (voir `get_graph`).
#[derive(Debug, Deserialize, JsonSchema)]
pub struct DecrireParams {
    /// Identifiant du nœud à décrire.
    pub noeud: u64,
}

/// Un réglage : un paramètre d'un nœud et sa valeur.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReglageParam {
    /// Identifiant du nœud.
    pub noeud: u64,
    /// Identifiant du paramètre (voir `describe_node`).
    pub param: String,
    /// Nouvelle valeur : nombre, booléen, texte, ou tableau de 2 / 3 / 4 nombres (vec2, vec3, couleur).
    pub valeur: Value,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReglagesParams {
    /// Réglages appliqués ensemble, en une seule étape d'annulation (Ctrl+Z ou `undo`).
    /// Exemple : [{"noeud": 4, "param": "couleur", "valeur": [1, 0, 0.2, 1]}, {"noeud": 4, "param": "rugosite", "valeur": 0.3}].
    pub reglages: Vec<ReglageParam>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct LienParams {
    /// Sortie d'où part le lien, au format `identifiant.port` (exemple : "12.sortie").
    pub de: String,
    /// Entrée où arrive le lien, au même format (exemple : "13.entree").
    pub vers: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GrouperParams {
    /// Identifiants des nœuds à regrouper ; ils doivent être au même niveau et ne pas être
    /// reliés à l'extérieur par une liaison de paramètre.
    pub noeuds: Vec<u64>,
    /// Nom du composant créé (absent : nom par défaut).
    pub nom: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DegrouperParams {
    /// Identifiant du composant à dégrouper.
    pub composant: u64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExposerParams {
    /// Identifiant du composant qui expose le paramètre.
    pub composant: u64,
    /// Identifiant du nœud contenu dans le composant.
    pub noeud: u64,
    /// Identifiant du paramètre de ce nœud.
    pub param: String,
    /// Nom du paramètre sur le composant (libellé par défaut).
    pub nom: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct OuvrirExempleParams {
    /// Chemin relatif de l'exemple, tel que renvoyé par `list_examples` (exemple : "v3/demo.projekt").
    pub nom: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SnapshotAParams {
    /// Identifiant du nœud à rendre ; absent : la sortie du projet.
    pub noeud: Option<u64>,
    /// Temps du projet en secondes (0 par défaut). Exclusif avec `position`.
    pub temps: Option<f32>,
    /// Position du transport Ableton en noires, comme `--snapshot-position` (120 BPM simulés).
    /// Exclusif avec `temps`.
    pub position: Option<f64>,
    /// Plus grand côté de l'image en pixels (512 par défaut, 2048 au plus).
    pub taille_max: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TransportParams {
    /// Action : `lecture` (reprend), `pause` (fige la position) ou `aller_a` (déplace la lecture).
    pub action: String,
    /// Position en secondes, requise pour `aller_a`.
    pub position: Option<f32>,
    /// Identifiant du nœud `audio.lecteur` ; absent : le premier Lecteur audio du projet.
    pub noeud: Option<u64>,
}

/// Un objet de la scène : une forme posée, habillée d'un matériau.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct ObjetScene {
    /// Forme : `sphere`, `cube`, `cylindre`, `tore` ou `plan`.
    pub forme: String,
    /// Position [x, y, z] dans la scène (0, 0, 0 par défaut).
    pub position: Option<[f32; 3]>,
    /// Couleur RVB ou RVBA, entre 0 et 1 (blanc par défaut).
    pub couleur: Option<Vec<f32>>,
    /// Rugosité : 0 brillant, 1 mat.
    pub rugosite: Option<f32>,
    /// Intensité de l'émission (0 : aucune ; au-delà de 1, l'objet rayonne et a un halo).
    pub emission: Option<f32>,
}

/// Caméra orbitale de la scène (nœud Caméra 3D). Absents : valeurs par défaut du nœud.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct CameraScene {
    /// Azimut en degrés (-360 à 360).
    pub azimut: Option<f32>,
    /// Élévation en degrés (-89 à 89).
    pub elevation: Option<f32>,
    /// Distance à la cible (0,1 à 100).
    pub distance: Option<f32>,
    /// Champ de vision en degrés (5 à 120).
    pub champ: Option<f32>,
    /// Point visé [x, y, z].
    pub cible: Option<[f32; 3]>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SceneParams {
    /// Objets à placer dans la scène (16 au plus).
    pub objets: Vec<ObjetScene>,
    /// Caméra ; absente : caméra par défaut.
    pub camera: Option<CameraScene>,
    /// Ajoute une lumière directionnelle blanche (vrai par défaut).
    pub lumiere: Option<bool>,
}

#[tool_router]
impl Outils {
    #[tool(
        name = "describe_capabilities",
        description = "Décrit les types de nœuds disponibles (ports, paramètres, plages, libellés, catégories), lus dans le registre, et le format des commandes d'apply_commands."
    )]
    async fn describe_capabilities(&self) -> CallToolResult {
        let types: Vec<_> = registry().list().collect();
        json_ok(json!({
            "types_de_noeuds": types,
            "types_de_ports": ["Texture", "Canaux", "Geometrie", "Valeur"],
            "commandes": {
                "ajouter_noeud": {"kind": "id d'un type de noeud", "position": "[x, y]", "nom": "optionnel", "ref": "nom local pour les commandes suivantes du lot", "params": "{param: valeur}"},
                "supprimer_noeud": {"noeud": "id ou ref"},
                "relier": {"de": {"noeud": "id ou ref", "port": "sortie"}, "vers": {"noeud": "id ou ref", "port": "entree"}},
                "delier": "comme relier",
                "regler_parametre": {"noeud": "id ou ref", "param": "id du parametre", "valeur": "nombre, booleen, texte, ou tableau de 2/3/4 nombres (vec2/vec3/couleur)"},
                "lier_modulation": {"noeud": "id ou ref", "param": "id", "source": "id ou ref d'un noeud Canaux", "canal": "nom", "echelle": 1.0, "decalage": 0.0, "plage": "[min, max] optionnel"},
                "delier_modulation": {"noeud": "id ou ref", "param": "id"},
                "deplacer_noeud": {"noeud": "id ou ref", "position": "[x, y]"},
                "renommer_noeud": {"noeud": "id ou ref", "nom": "texte"},
                "ranger_noeuds": {"composant": "id d'un composant, optionnel (racine si absent)", "noeuds": "ids optionnels (tout le niveau si absent)"},
                "grouper": {"noeuds": "ids ou refs de même niveau", "nom": "optionnel", "ref": "nom local pour le composant créé"},
                "degrouper": {"composant": "id ou ref d'un composant"},
                "exposer_parametre": {"composant": "id ou ref", "noeud": "id ou ref d'un nœud contenu", "param": "id du paramètre", "nom": "optionnel"},
                "masquer_parametre": {"composant": "id ou ref", "nom": "nom exposé à retirer"}
            }
        }))
    }

    #[tool(
        name = "get_graph",
        description = "Renvoie le graphe courant en JSON (nœuds, liens, paramètres, liaisons, résolution) et le composant ouvert dans l'éditeur."
    )]
    async fn get_graph(&self) -> CallToolResult {
        match self.demander(Requete::Graphe).await {
            Ok(Reponse::Graphe(e)) => json_ok(json!({
                "projet": e.chemin,
                "pid": std::process::id(),
                "composant_courant": e.composant_courant.map(|c| c.0),
                "peut_annuler": e.peut_annuler,
                "peut_refaire": e.peut_refaire,
                "graphe": e.graphe,
            })),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    #[tool(
        name = "arrange_nodes",
        description = "Range les nœuds d'un composant (ou de la racine) de gauche à droite selon le flux : colonnes par profondeur, ordre qui limite les croisements, espacement selon la taille des nœuds. Sans `noeuds`, range tout le niveau. Un seul lot, annulable d'un seul undo."
    )]
    async fn arrange_nodes(&self, Parameters(p): Parameters<ArrangeNodesParams>) -> CallToolResult {
        let commande = CommandeMcp::RangerNoeuds {
            composant: p.composant.map(NoeudMcp::Id),
            noeuds: p.noeuds.map(|v| v.into_iter().map(NoeudMcp::Id).collect()),
        };
        match self.demander(Requete::Appliquer(vec![commande])).await {
            Ok(Reponse::Appliquer(Ok(r))) => json_ok(json!({ "applique": true, "revision": r.revision })),
            Ok(Reponse::Appliquer(Err(e))) => json_erreur(json!({ "applique": false, "erreurs": e })),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    #[tool(
        name = "apply_commands",
        description = "Applique un lot atomique de commandes : ajouter, supprimer, relier, délier, régler un paramètre, lier une modulation, grouper, dégrouper, exposer ou masquer un paramètre, ranger. Tout le lot est validé d'abord : à la moindre erreur rien n'est appliqué et les erreurs sont listées par commande. Renvoie les ids créés (une `ref` donnée à un nœud ou à un groupe sert ensuite dans le même lot). Le lot est annulable d'un seul undo. Exemple : {\"commandes\": [{\"op\": \"ajouter_noeud\", \"kind\": \"texture.couleur\", \"ref\": \"c\"}, {\"op\": \"ajouter_noeud\", \"kind\": \"sortie.ecran\", \"ref\": \"s\"}, {\"op\": \"relier\", \"de\": {\"noeud\": \"c\", \"port\": \"sortie\"}, \"vers\": {\"noeud\": \"s\", \"port\": \"entree\"}}]}."
    )]
    async fn apply_commands(&self, Parameters(p): Parameters<ApplyCommandsParams>) -> CallToolResult {
        self.appliquer(p.commandes).await
    }

    #[tool(
        name = "create_shader",
        description = "Crée un nœud shader (WGSL ou GLSL) avec son code et renvoie son id, ainsi que l'erreur de compilation éventuelle (le nœud est créé même si le code est invalide ; corriger avec apply_commands, regler_parametre sur `code`)."
    )]
    async fn create_shader(&self, Parameters(p): Parameters<CreateShaderParams>) -> CallToolResult {
        let kind = match p.langage {
            Langage::Wgsl => "texture.shader",
            Langage::Glsl => "texture.glsl",
        };
        let cmd = CommandeMcp::AjouterNoeud {
            kind: kind.into(),
            position: p.position.unwrap_or_default(),
            nom: p.nom,
            ref_: None,
            params: [("code".to_string(), Value::String(p.code))].into(),
        };
        let id = match self.demander(Requete::Appliquer(vec![cmd])).await {
            Ok(Reponse::Appliquer(Ok(r))) => match r.ids_crees.first() {
                Some(c) => c.id,
                None => return inattendu(),
            },
            Ok(Reponse::Appliquer(Err(e))) => return json_erreur(json!({ "cree": false, "erreurs": e })),
            Ok(_) => return inattendu(),
            Err(m) => return texte_erreur(m),
        };
        match self.demander(Requete::Erreurs).await {
            Ok(Reponse::Erreurs(r)) => {
                let erreur = r.erreurs.iter().find(|e| e.noeud == id).map(|e| e.message.clone());
                json_ok(json!({ "cree": true, "id": id, "erreur": erreur, "note": r.note }))
            }
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    #[tool(
        name = "get_errors",
        description = "Liste les erreurs par nœud (shader invalide, fichier introuvable...). Évalue le graphe d'abord si le rendu est disponible."
    )]
    async fn get_errors(&self) -> CallToolResult {
        match self.demander(Requete::Erreurs).await {
            Ok(Reponse::Erreurs(r)) => json_ok(json!({ "erreurs": r.erreurs, "note": r.note })),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    #[tool(
        name = "snapshot",
        description = "Capture en image PNG la texture d'un nœud, ou la sortie si aucun nœud n'est donné. `taille_max` borne le plus grand côté (512 par défaut)."
    )]
    async fn snapshot(&self, Parameters(p): Parameters<SnapshotParams>) -> CallToolResult {
        let taille_max = p.taille_max.unwrap_or(TAILLE_SNAPSHOT_DEFAUT).clamp(1, TAILLE_SNAPSHOT_MAX);
        match self.demander(Requete::Snapshot { noeud: p.noeud.map(NodeId), taille_max }).await {
            Ok(Reponse::Snapshot(Ok(png))) => {
                let b64 = base64::engine::general_purpose::STANDARD.encode(png);
                CallToolResult::success(vec![ContentBlock::image(b64, "image/png")])
            }
            Ok(Reponse::Snapshot(Err(m))) => texte_erreur(m),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    #[tool(
        name = "undo",
        description = "Annule la dernière modification du graphe, si elle vient du MCP (un lot d'apply_commands s'annule d'un coup). Refusé si elle vient de l'utilisateur, sauf force=true."
    )]
    async fn undo(&self, Parameters(p): Parameters<HistoriqueParams>) -> CallToolResult {
        self.historique(Requete::Annuler { force: p.force.unwrap_or(false) }).await
    }

    #[tool(
        name = "redo",
        description = "Rétablit la dernière modification annulée, si elle vient du MCP. Refusé si elle vient de l'utilisateur, sauf force=true."
    )]
    async fn redo(&self, Parameters(p): Parameters<HistoriqueParams>) -> CallToolResult {
        self.historique(Requete::Refaire { force: p.force.unwrap_or(false) }).await
    }

    #[tool(
        name = "get_canaux",
        description = "Valeurs courantes des canaux des nœuds Canaux (audio.analyse, valeur.lfo...), telles que la dernière image rendue les a produites : nom du nœud et nom de chaque canal. Tous les nœuds Canaux si `noeuds` est absent. Utile pour régler des seuils d'analyse audio."
    )]
    async fn get_canaux(&self, Parameters(p): Parameters<CanauxParams>) -> CallToolResult {
        let noeuds = p.noeuds.map(|ids| ids.into_iter().map(NodeId).collect());
        match self.demander(Requete::Canaux { noeuds }).await {
            Ok(Reponse::Canaux(Ok(n))) => json_ok(json!({ "noeuds": n })),
            Ok(Reponse::Canaux(Err(m))) => texte_erreur(m),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    #[tool(
        name = "save_project",
        description = "Enregistre le projet ouvert, dans `chemin` s'il est donné (sinon dans le fichier du projet). `chemin` doit se terminer par .projekt, et son dossier exister. Un fichier existant qui n'est pas le projet ouvert n'est écrasé qu'avec ecraser=true. Renvoie le fichier écrit."
    )]
    async fn save_project(&self, Parameters(p): Parameters<EnregistrerParams>) -> CallToolResult {
        let chemin = p.chemin.map(PathBuf::from);
        let ecraser = p.ecraser.unwrap_or(false);
        match self.demander(Requete::Enregistrer { chemin, ecraser }).await {
            Ok(Reponse::Chemin(Ok(c))) => json_ok(json!({ "enregistre": true, "chemin": c, "pid": std::process::id() })),
            Ok(Reponse::Chemin(Err(m))) => texte_erreur(m),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    #[tool(
        name = "open_project",
        description = "Ouvre un fichier .projekt à la place du projet courant. `chemin` doit se terminer par .projekt. Refusé si le projet courant a des modifications non enregistrées : enregistrer d'abord (save_project)."
    )]
    async fn open_project(&self, Parameters(p): Parameters<OuvrirParams>) -> CallToolResult {
        match self.demander(Requete::Ouvrir { chemin: PathBuf::from(p.chemin) }).await {
            Ok(Reponse::Chemin(Ok(c))) => json_ok(json!({ "ouvert": true, "chemin": c, "pid": std::process::id() })),
            Ok(Reponse::Chemin(Err(m))) => texte_erreur(m),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    #[tool(
        name = "set_preview_mode",
        description = "Règle le mode d'aperçu des nœuds (tous, sortie, survol, fige) et la pause de l'animation du projet. Sans paramètre, renvoie le réglage courant. Le mode est mémorisé dans la configuration de Projekt. La pause gèle le temps du projet : la sortie reste affichée."
    )]
    async fn set_preview_mode(&self, Parameters(p): Parameters<SetPreviewModeParams>) -> CallToolResult {
        let demande = DemandeApercu { mode: p.mode, pause: p.pause };
        match self.demander(Requete::ModeApercu(demande)).await {
            Ok(Reponse::ModeApercu(Ok(e))) => json_ok(json!(e)),
            Ok(Reponse::ModeApercu(Err(m))) => texte_erreur(m),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    #[tool(
        name = "get_ableton",
        description = "Instantané de l'état Ableton Live reçu par Projekt Link (transport, notes, macros, niveau), s'il est disponible."
    )]
    async fn get_ableton(&self) -> CallToolResult {
        match self.demander(Requete::Ableton).await {
            Ok(Reponse::Ableton(Some(v))) => json_ok(json!({ "disponible": true, "ableton": v })),
            Ok(Reponse::Ableton(None)) => json_ok(json!({ "disponible": false })),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    #[tool(
        name = "get_performance",
        description = "Coût GPU réel mesuré avec les requêtes de temps de wgpu : temps GPU de l'image (ms), cadence réelle de la sortie (images par seconde, distincte de celle de l'interface) et, par nœud, temps GPU (ms) et part de l'image, triés du plus coûteux au moins coûteux. La lecture est différée d'une ou deux images. `disponible: false` si le GPU n'a pas les requêtes de temps."
    )]
    async fn get_performance(&self) -> CallToolResult {
        match self.demander(Requete::Performance).await {
            Ok(Reponse::Performance(Ok(v))) => json_ok(v),
            Ok(Reponse::Performance(Err(m))) => texte_erreur(m),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    #[tool(
        name = "describe_node",
        description = "Décrit un nœud : type, nom, composant parent ; chaque paramètre avec sa valeur, sa valeur par défaut, ses bornes, son unité, ses choix et sa modulation (liaison à un canal) ; les entrées et sorties avec leurs liens (`identifiant.port`) ; l'erreur éventuelle du nœud ; et, pour un nœud Canaux, les valeurs courantes de ses canaux. Exemple : {\"noeud\": 4}."
    )]
    async fn describe_node(&self, Parameters(p): Parameters<DecrireParams>) -> CallToolResult {
        let e = match self.demander(Requete::Graphe).await {
            Ok(Reponse::Graphe(e)) => e,
            Ok(_) => return inattendu(),
            Err(m) => return texte_erreur(m),
        };
        let g = &e.graphe;
        let id = NodeId(p.noeud);
        let Some(n) = g.node(id) else { return texte_erreur(format!("nœud {} introuvable (voir get_graph)", p.noeud)) };
        let def = registry().get(&n.kind);
        let parametres: Vec<Value> = def
            .map(|d| {
                d.parametres
                    .iter()
                    .map(|pd| {
                        let valeur = n.params.get(&pd.id).cloned().unwrap_or_else(|| pd.defaut.clone());
                        let mut o = json!({
                            "id": pd.id,
                            "libelle": pd.libelle,
                            "type": pd.type_,
                            "valeur": valeur_json(&valeur),
                            "defaut": valeur_json(&pd.defaut),
                        });
                        if let Some(min) = pd.min {
                            o["min"] = json!(min);
                        }
                        if let Some(max) = pd.max {
                            o["max"] = json!(max);
                        }
                        if let Some(unite) = &pd.unite {
                            o["unite"] = json!(unite);
                        }
                        if !pd.choix.is_empty() {
                            o["choix"] = json!(pd.choix);
                        }
                        if let Some(l) = n.liaisons.get(&pd.id) {
                            o["modulation"] = json!({
                                "source": l.source.0,
                                "canal": l.canal,
                                "echelle": l.echelle,
                                "decalage": l.decalage,
                                "plage": l.plage,
                            });
                        }
                        o
                    })
                    .collect()
            })
            .unwrap_or_default();
        let entrees: Vec<Value> = g
            .entrees_de(id)
            .iter()
            .map(|pd| {
                let relie = g
                    .links()
                    .find(|l| l.to.node == id && l.to.port == pd.nom)
                    .map(|l| format!("{}.{}", l.from.node.0, l.from.port));
                json!({"nom": pd.nom, "type": pd.type_, "optionnel": pd.optionnel, "relie": relie})
            })
            .collect();
        let sorties: Vec<Value> = g
            .sorties_de(id)
            .iter()
            .map(|pd| {
                let vers: Vec<String> = g
                    .links()
                    .filter(|l| l.from.node == id && l.from.port == pd.nom)
                    .map(|l| format!("{}.{}", l.to.node.0, l.to.port))
                    .collect();
                json!({"nom": pd.nom, "type": pd.type_, "relie_a": vers})
            })
            .collect();
        let (erreur, note) = match self.demander(Requete::Erreurs).await {
            Ok(Reponse::Erreurs(r)) => (r.erreurs.into_iter().find(|x| x.noeud == p.noeud).map(|x| x.message), r.note),
            Ok(_) => return inattendu(),
            Err(m) => return texte_erreur(m),
        };
        let mut sortie = json!({
            "id": p.noeud,
            "kind": n.kind,
            "libelle_type": def.map(|d| d.libelle.clone()),
            "nom": n.nom,
            "position": n.position,
            "composant": n.parent.map(|c| c.0),
            "parametres": parametres,
            "entrees": entrees,
            "sorties": sorties,
            "erreur": erreur,
        });
        if let Some(note) = note {
            sortie["note"] = json!(note);
        }
        if produit_des_canaux(&n.kind) {
            match self.demander(Requete::Canaux { noeuds: Some(vec![id]) }).await {
                Ok(Reponse::Canaux(Ok(v))) => {
                    let canaux = v.first().map(|c| c.canaux.clone()).unwrap_or_default();
                    sortie["canaux"] = json!(canaux);
                }
                Ok(Reponse::Canaux(Err(m))) => sortie["canaux_erreur"] = json!(m),
                Ok(_) => return inattendu(),
                Err(m) => return texte_erreur(m),
            }
        }
        json_ok(sortie)
    }

    #[tool(
        name = "set_params",
        description = "Règle plusieurs paramètres de plusieurs nœuds d'un coup, en une seule étape d'annulation (un seul undo les défait tous). Tout est validé d'abord : une valeur refusée n'applique rien. Exemple : {\"reglages\": [{\"noeud\": 4, \"param\": \"couleur\", \"valeur\": [1, 0, 0.2, 1]}, {\"noeud\": 9, \"param\": \"vitesse\", \"valeur\": 0.5}]}."
    )]
    async fn set_params(&self, Parameters(p): Parameters<ReglagesParams>) -> CallToolResult {
        if p.reglages.is_empty() {
            return texte_erreur("aucun réglage donné : `reglages` est une liste non vide");
        }
        let commandes = p
            .reglages
            .into_iter()
            .map(|r| CommandeMcp::ReglerParametre { noeud: NoeudMcp::Id(r.noeud), param: r.param, valeur: r.valeur })
            .collect();
        self.appliquer(commandes).await
    }

    #[tool(
        name = "connect",
        description = "Relie une sortie à une entrée, sans passer par apply_commands. Les ports s'écrivent `identifiant.port` : exemple {\"de\": \"12.sortie\", \"vers\": \"13.entree\"}. Annulable d'un undo. Les types doivent être compatibles (voir describe_node)."
    )]
    async fn connect(&self, Parameters(p): Parameters<LienParams>) -> CallToolResult {
        let (de, vers) = match (port_de_texte(&p.de), port_de_texte(&p.vers)) {
            (Ok(de), Ok(vers)) => (de, vers),
            (Err(m), _) | (_, Err(m)) => return texte_erreur(m),
        };
        self.appliquer(vec![CommandeMcp::Relier { de, vers }]).await
    }

    #[tool(
        name = "disconnect",
        description = "Supprime le lien entre une sortie et une entrée. Même écriture que connect : exemple {\"de\": \"12.sortie\", \"vers\": \"13.entree\"}. Annulable d'un undo."
    )]
    async fn disconnect(&self, Parameters(p): Parameters<LienParams>) -> CallToolResult {
        let (de, vers) = match (port_de_texte(&p.de), port_de_texte(&p.vers)) {
            (Ok(de), Ok(vers)) => (de, vers),
            (Err(m), _) | (_, Err(m)) => return texte_erreur(m),
        };
        self.appliquer(vec![CommandeMcp::Delier { de, vers }]).await
    }

    #[tool(
        name = "group_nodes",
        description = "Regroupe des nœuds d'un même niveau dans un nouveau composant. Les liens qui sortent de la sélection deviennent des ports du composant. Renvoie l'identifiant du composant créé (`composant`). Annulable d'un undo. Exemple : {\"noeuds\": [4, 5, 6], \"nom\": \"Flou doux\"}."
    )]
    async fn group_nodes(&self, Parameters(p): Parameters<GrouperParams>) -> CallToolResult {
        if p.noeuds.is_empty() {
            return texte_erreur("aucun nœud à regrouper : `noeuds` est une liste non vide");
        }
        let commande = CommandeMcp::Grouper {
            noeuds: p.noeuds.into_iter().map(NoeudMcp::Id).collect(),
            nom: p.nom,
            ref_: None,
        };
        self.appliquer_avec_composant(commande).await
    }

    #[tool(
        name = "ungroup",
        description = "Dégroupe un composant : son contenu revient à son niveau et les liens qui passaient par ses ports sont rétablis. Le composant disparaît. Annulable d'un undo. Exemple : {\"composant\": 12}."
    )]
    async fn ungroup(&self, Parameters(p): Parameters<DegrouperParams>) -> CallToolResult {
        self.appliquer(vec![CommandeMcp::Degrouper { composant: NoeudMcp::Id(p.composant) }]).await
    }

    #[tool(
        name = "expose_param",
        description = "Expose un paramètre d'un nœud contenu dans un composant, sur le composant lui-même, pour le régler depuis l'extérieur. Le paramètre interne ne change pas. Exemple : {\"composant\": 12, \"noeud\": 15, \"param\": \"flou\", \"nom\": \"Intensité\"}. Annulable d'un undo."
    )]
    async fn expose_param(&self, Parameters(p): Parameters<ExposerParams>) -> CallToolResult {
        self.appliquer(vec![CommandeMcp::ExposerParametre {
            composant: NoeudMcp::Id(p.composant),
            noeud: NoeudMcp::Id(p.noeud),
            param: p.param,
            nom: p.nom,
        }])
        .await
    }

    #[tool(
        name = "list_examples",
        description = "Liste les projets d'exemple (fichiers .projekt du dossier examples du dépôt), par chemin relatif, à passer à open_example. Exemple de réponse : {\"exemples\": [\"v3/demo.projekt\", \"coin/...\"]}."
    )]
    async fn list_examples(&self) -> CallToolResult {
        let dossier = match self.dossier_des_exemples().await {
            Ok(d) => d,
            Err(r) => return r,
        };
        let mut exemples = Vec::new();
        collecter_exemples(&dossier, &dossier, &mut exemples);
        exemples.sort();
        json_ok(json!({ "dossier": dossier, "exemples": exemples }))
    }

    #[tool(
        name = "open_example",
        description = "Ouvre un projet d'exemple à la place du projet courant (refusé si celui-ci a des modifications non enregistrées). `nom` est le chemin relatif donné par list_examples, exemple : {\"nom\": \"v3/demo.projekt\"}."
    )]
    async fn open_example(&self, Parameters(p): Parameters<OuvrirExempleParams>) -> CallToolResult {
        let dossier = match self.dossier_des_exemples().await {
            Ok(d) => d,
            Err(r) => return r,
        };
        let relatif = Path::new(&p.nom);
        if relatif.components().any(|c| !matches!(c, Component::Normal(_))) {
            return texte_erreur(format!("nom refusé : {} doit être un chemin relatif sous les exemples (voir list_examples)", p.nom));
        }
        let chemin = dossier.join(relatif);
        if !chemin.is_file() {
            return texte_erreur(format!("exemple introuvable : {} (voir list_examples)", p.nom));
        }
        match self.demander(Requete::Ouvrir { chemin }).await {
            Ok(Reponse::Chemin(Ok(c))) => json_ok(json!({
                "ouvert": true, "exemple": p.nom, "chemin": c, "pid": std::process::id()
            })),
            Ok(Reponse::Chemin(Err(m))) => texte_erreur(m),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    #[tool(
        name = "snapshot_at",
        description = "Image PNG de la sortie (ou d'un nœud) à un instant donné : `temps` en secondes du projet, ou `position` en noires du transport Ableton (120 BPM simulés, comme --snapshot-position). Le rendu se fait à part : il ne change ni l'affichage, ni la lecture, ni l'état des nœuds temporels. Exemples : {\"temps\": 12.5}, {\"position\": 32, \"noeud\": 7, \"taille_max\": 1024}."
    )]
    async fn snapshot_at(&self, Parameters(p): Parameters<SnapshotAParams>) -> CallToolResult {
        let moment = match (p.temps, p.position) {
            (Some(_), Some(_)) => return texte_erreur("donner `temps` ou `position`, pas les deux"),
            (Some(t), None) if t.is_finite() && t >= 0.0 => Moment::Temps(t),
            (None, Some(q)) if q.is_finite() && q >= 0.0 => Moment::Position(q),
            (None, None) => Moment::Temps(0.0),
            _ => return texte_erreur("temps (secondes) ou position (noires) : un nombre positif ou nul"),
        };
        let taille_max = p.taille_max.unwrap_or(TAILLE_SNAPSHOT_DEFAUT).clamp(1, TAILLE_SNAPSHOT_MAX);
        let demande = DemandeCadrage { noeud: p.noeud.map(NodeId), moment, taille_max };
        match self.demander(Requete::CadrageA(demande)).await {
            Ok(Reponse::CadrageA(Ok(png))) => {
                let b64 = base64::engine::general_purpose::STANDARD.encode(png);
                CallToolResult::success(vec![ContentBlock::image(b64, "image/png")])
            }
            Ok(Reponse::CadrageA(Err(m))) => texte_erreur(m),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    #[tool(
        name = "transport",
        description = "Commande le transport d'un Lecteur audio (nœud audio.lecteur) : `lecture` (reprend), `pause` (fige la position), `aller_a` (déplace la lecture à `position`, en secondes). `noeud` absent : le premier Lecteur audio du projet. Exemples : {\"action\": \"pause\"}, {\"action\": \"aller_a\", \"position\": 42.5, \"noeud\": 3}. Les positions se lisent ensuite dans get_canaux (canaux `position` et `duree`)."
    )]
    async fn transport(&self, Parameters(p): Parameters<TransportParams>) -> CallToolResult {
        let action = match p.action.as_str() {
            "lecture" => ActionTransport::Lecture,
            "pause" => ActionTransport::Pause,
            "aller_a" => ActionTransport::AllerA,
            autre => return texte_erreur(format!("action « {autre} » inconnue : lecture, pause ou aller_a")),
        };
        let position = match (action, p.position) {
            (ActionTransport::AllerA, None) => return texte_erreur("aller_a attend `position`, en secondes"),
            (_, Some(x)) if !x.is_finite() || x < 0.0 => return texte_erreur("`position` : un nombre positif ou nul, en secondes"),
            (_, x) => x,
        };
        let graphe = match self.demander(Requete::Graphe).await {
            Ok(Reponse::Graphe(e)) => e.graphe,
            Ok(_) => return inattendu(),
            Err(m) => return texte_erreur(m),
        };
        let noeud = match p.noeud {
            Some(id) => match graphe.node(NodeId(id)) {
                Some(n) if n.kind == "audio.lecteur" => NodeId(id),
                Some(n) => return texte_erreur(format!("le nœud {id} est {} et non un Lecteur audio", n.kind)),
                None => return texte_erreur(format!("nœud {id} introuvable (voir get_graph)")),
            },
            None => match graphe.nodes().find(|n| n.kind == "audio.lecteur") {
                Some(n) => n.id,
                None => return texte_erreur("aucun Lecteur audio (audio.lecteur) dans le projet"),
            },
        };
        match self.demander(Requete::Transport(DemandeTransport { noeud, action, position })).await {
            Ok(Reponse::Transport(Ok(v))) => json_ok(v),
            Ok(Reponse::Transport(Err(m))) => texte_erreur(m),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    #[tool(
        name = "create_scene_3d",
        description = "Crée d'un coup une scène 3D type : un Rendu 3D relié à la sortie, une Caméra 3D, une lumière directionnelle (sauf `lumiere: false`), et pour chaque objet une forme, une Transformation (position), un Matériau (couleur, rugosité, émission) branché sur le Rendu. Un seul lot, annulable d'un undo. Renvoie les identifiants créés. Exemple : {\"objets\": [{\"forme\": \"sphere\", \"couleur\": [1, 0.6, 0.2], \"emission\": 2}, {\"forme\": \"cube\", \"position\": [2.5, 0, 0]}], \"camera\": {\"azimut\": 40, \"elevation\": 15, \"distance\": 6}}."
    )]
    async fn create_scene_3d(&self, Parameters(p): Parameters<SceneParams>) -> CallToolResult {
        match construire_scene(&p) {
            Ok(commandes) => {
                match self.demander(Requete::Appliquer(commandes)).await {
                    Ok(Reponse::Appliquer(Ok(r))) => {
                        let id = |nom: &str| r.ids_crees.iter().find(|c| c.ref_.as_deref() == Some(nom)).map(|c| c.id);
                        let objets: Vec<Value> = (0..p.objets.len())
                            .map(|i| {
                                json!({
                                    "forme": id(&format!("forme{i}")),
                                    "transformation": id(&format!("pos{i}")),
                                    "materiau": id(&format!("mat{i}")),
                                })
                            })
                            .collect();
                        json_ok(json!({
                            "applique": true,
                            "rendu": id("rendu"),
                            "sortie": id("ecran"),
                            "camera": id("camera"),
                            "lumiere": id("lumiere"),
                            "objets": objets,
                            "revision": r.revision,
                        }))
                    }
                    Ok(Reponse::Appliquer(Err(e))) => json_erreur(json!({ "applique": false, "erreurs": e })),
                    Ok(_) => inattendu(),
                    Err(m) => texte_erreur(m),
                }
            }
            Err(m) => texte_erreur(m),
        }
    }
}

impl Outils {
    /// Applique un lot et renvoie le même format que `apply_commands`.
    async fn appliquer(&self, commandes: Vec<CommandeMcp>) -> CallToolResult {
        match self.demander(Requete::Appliquer(commandes)).await {
            Ok(Reponse::Appliquer(Ok(r))) => json_ok(json!({
                "applique": true, "ids_crees": r.ids_crees, "revision": r.revision
            })),
            Ok(Reponse::Appliquer(Err(e))) => json_erreur(json!({ "applique": false, "erreurs": e })),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    /// Applique une commande qui crée un composant : renvoie son identifiant dans `composant`.
    async fn appliquer_avec_composant(&self, commande: CommandeMcp) -> CallToolResult {
        match self.demander(Requete::Appliquer(vec![commande])).await {
            Ok(Reponse::Appliquer(Ok(r))) => json_ok(json!({
                "applique": true,
                "composant": r.ids_crees.first().map(|c| c.id),
                "ids_crees": r.ids_crees,
                "revision": r.revision,
            })),
            Ok(Reponse::Appliquer(Err(e))) => json_erreur(json!({ "applique": false, "erreurs": e })),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }

    /// Dossier des exemples, ou l'erreur à renvoyer au client.
    async fn dossier_des_exemples(&self) -> Result<PathBuf, CallToolResult> {
        match self.demander(Requete::Exemples).await {
            Ok(Reponse::Exemples(Some(d))) => Ok(d),
            Ok(Reponse::Exemples(None)) => Err(texte_erreur("aucun dossier d'exemples accessible depuis cette instance de Projekt")),
            Ok(_) => Err(inattendu()),
            Err(m) => Err(texte_erreur(m)),
        }
    }

    async fn historique(&self, requete: Requete) -> CallToolResult {
        match self.demander(requete).await {
            Ok(Reponse::Historique(Ok(r))) => json_ok(json!(r)),
            Ok(Reponse::Historique(Err(m))) => texte_erreur(m),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }
}

/// Port désigné par `identifiant.port` (exemple : "12.sortie"). Le nœud doit être un identifiant.
fn port_de_texte(s: &str) -> Result<PortMcp, String> {
    let (noeud, port) = s
        .trim()
        .rsplit_once('.')
        .ok_or_else(|| format!("port « {s} » : écrire identifiant.port, par exemple 12.sortie"))?;
    let id: u64 = noeud
        .trim()
        .parse()
        .map_err(|_| format!("port « {s} » : le nœud doit être un identifiant numérique (voir get_graph)"))?;
    if port.trim().is_empty() {
        return Err(format!("port « {s} » : le nom du port manque après le point"));
    }
    Ok(PortMcp { noeud: NoeudMcp::Id(id), port: port.trim().to_string() })
}

/// Fichiers `.projekt` sous `dossier`, par chemin relatif à `racine` (avec `/`).
fn collecter_exemples(racine: &Path, dossier: &Path, sortie: &mut Vec<String>) {
    let Ok(entrees) = std::fs::read_dir(dossier) else { return };
    for entree in entrees.flatten() {
        let chemin = entree.path();
        if chemin.is_dir() {
            collecter_exemples(racine, &chemin, sortie);
        } else if chemin.extension().is_some_and(|e| e == "projekt")
            && let Ok(rel) = chemin.strip_prefix(racine)
        {
            sortie.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// Type de nœud de géométrie pour une forme de `create_scene_3d`.
fn forme_kind(forme: &str) -> Result<&'static str, String> {
    Ok(match forme {
        "sphere" => "geometrie.sphere",
        "cube" => "geometrie.cube",
        "cylindre" => "geometrie.cylindre",
        "tore" => "geometrie.tore",
        "plan" => "geometrie.plan",
        autre => return Err(format!("forme « {autre} » inconnue : sphere, cube, cylindre, tore ou plan")),
    })
}

/// Couleur RVB ou RVBA (alpha 1 par défaut) : le matériau attend quatre nombres.
fn couleur4(c: &[f32]) -> Result<[f32; 4], String> {
    match c {
        [r, g, b] => Ok([*r, *g, *b, 1.0]),
        [r, g, b, a] => Ok([*r, *g, *b, *a]),
        _ => Err("couleur : 3 ou 4 nombres (RVB ou RVBA, entre 0 et 1)".into()),
    }
}

/// Nombre d'entrées objet du nœud Rendu 3D.
const OBJETS_SCENE_MAX: usize = 16;

fn ajouter(kind: &str, nom_ref: &str, position: [f32; 2], params: Vec<(&str, Value)>) -> CommandeMcp {
    CommandeMcp::AjouterNoeud {
        kind: kind.into(),
        position,
        nom: None,
        ref_: Some(nom_ref.into()),
        params: params.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
    }
}

fn relier(de: &str, port_de: &str, vers: &str, port_vers: &str) -> CommandeMcp {
    CommandeMcp::Relier {
        de: PortMcp { noeud: NoeudMcp::Ref(de.into()), port: port_de.into() },
        vers: PortMcp { noeud: NoeudMcp::Ref(vers.into()), port: port_vers.into() },
    }
}

/// Lot de commandes d'une scène 3D type (voir `create_scene_3d`). Les nœuds portent des `ref`
/// (`rendu`, `ecran`, `camera`, `lumiere`, `forme{i}`, `pos{i}`, `mat{i}`) pour la réponse.
fn construire_scene(p: &SceneParams) -> Result<Vec<CommandeMcp>, String> {
    if p.objets.len() > OBJETS_SCENE_MAX {
        return Err(format!("trop d'objets : {OBJETS_SCENE_MAX} au plus dans une scène (reçu {})", p.objets.len()));
    }
    let mut cmds = vec![
        ajouter("texture.rendu3d", "rendu", [720.0, 0.0], vec![]),
        ajouter("sortie.ecran", "ecran", [960.0, 0.0], vec![]),
        relier("rendu", "sortie", "ecran", "entree"),
    ];
    let mut cam: Vec<(&str, Value)> = vec![];
    if let Some(c) = &p.camera {
        for (nom, valeur) in [("azimut", c.azimut), ("elevation", c.elevation), ("distance", c.distance), ("champ", c.champ)] {
            if let Some(v) = valeur {
                cam.push((nom, json!(v)));
            }
        }
        if let Some(t) = c.cible {
            cam.push(("cible_x", json!(t[0])));
            cam.push(("cible_y", json!(t[1])));
            cam.push(("cible_z", json!(t[2])));
        }
    }
    cmds.push(ajouter("canaux.camera3d", "camera", [720.0, 300.0], cam));
    cmds.push(relier("camera", "sortie", "rendu", "camera"));
    if p.lumiere.unwrap_or(true) {
        cmds.push(ajouter("geometrie.lumiere", "lumiere", [720.0, 520.0], vec![]));
        cmds.push(relier("lumiere", "sortie", "rendu", "lumiere1"));
    }
    for (i, o) in p.objets.iter().enumerate() {
        let kind = forme_kind(&o.forme)?;
        let y = 220.0 * i as f32;
        let (forme, pos, mat) = (format!("forme{i}"), format!("pos{i}"), format!("mat{i}"));
        let t = o.position.unwrap_or([0.0; 3]);
        let mut params: Vec<(&str, Value)> = vec![
            ("position_x", json!(t[0])),
            ("position_y", json!(t[1])),
            ("position_z", json!(t[2])),
        ];
        let mut materiau: Vec<(&str, Value)> = vec![];
        if let Some(c) = &o.couleur {
            materiau.push(("couleur", json!(couleur4(c)?)));
        }
        if let Some(r) = o.rugosite {
            materiau.push(("rugosite", json!(r)));
        }
        if let Some(e) = o.emission {
            materiau.push(("emission_intensite", json!(e)));
        }
        cmds.push(ajouter(kind, &forme, [0.0, y], vec![]));
        cmds.push(ajouter("geometrie.transformation", &pos, [240.0, y], std::mem::take(&mut params)));
        cmds.push(ajouter("geometrie.materiau", &mat, [480.0, y], materiau));
        cmds.push(relier(&forme, "sortie", &pos, "entree"));
        cmds.push(relier(&pos, "sortie", &mat, "geometrie"));
        cmds.push(relier(&mat, "sortie", "rendu", &format!("objet{}", i + 1)));
    }
    Ok(cmds)
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Outils {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "Serveur MCP de Projekt : lis le graphe (get_graph, describe_node, describe_capabilities), modifie-le \
             (apply_commands en lot atomique ; set_params, connect, disconnect, group_nodes, ungroup, expose_param, \
             create_scene_3d), vérifie (get_errors, snapshot, snapshot_at, get_canaux), pilote le transport d'un \
             Lecteur audio (transport), annule (undo, seulement ses propres modifications sauf force) et enregistre \
             (save_project, open_project, list_examples, open_example pour les exemples).",
        )
    }
}
