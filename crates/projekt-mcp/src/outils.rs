//! Les outils MCP (noms anglais, descriptions en français).

use std::path::PathBuf;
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

use crate::commandes::{CommandeMcp, NoeudMcp};
use crate::serveur::Reveil;
use crate::{DemandeApercu, Message, Reponse, Requete, TAILLE_SNAPSHOT_DEFAUT, TAILLE_SNAPSHOT_MAX};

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
                "ranger_noeuds": {"composant": "id d'un composant, optionnel (racine si absent)", "noeuds": "ids optionnels (tout le niveau si absent)"}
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
        description = "Applique un lot atomique de commandes (ajouter, supprimer, relier, délier, régler un paramètre, lier une modulation...). Tout le lot est validé d'abord : à la moindre erreur rien n'est appliqué et les erreurs sont listées par commande. Renvoie les ids créés. Le lot est annulable d'un seul undo."
    )]
    async fn apply_commands(&self, Parameters(p): Parameters<ApplyCommandsParams>) -> CallToolResult {
        match self.demander(Requete::Appliquer(p.commandes)).await {
            Ok(Reponse::Appliquer(Ok(r))) => json_ok(json!({
                "applique": true, "ids_crees": r.ids_crees, "revision": r.revision
            })),
            Ok(Reponse::Appliquer(Err(e))) => json_erreur(json!({ "applique": false, "erreurs": e })),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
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
}

impl Outils {
    async fn historique(&self, requete: Requete) -> CallToolResult {
        match self.demander(requete).await {
            Ok(Reponse::Historique(Ok(r))) => json_ok(json!(r)),
            Ok(Reponse::Historique(Err(m))) => texte_erreur(m),
            Ok(_) => inattendu(),
            Err(m) => texte_erreur(m),
        }
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Outils {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "Serveur MCP de Projekt : lis le graphe (get_graph, describe_capabilities), modifie-le par lots \
             atomiques (apply_commands, create_shader), vérifie (get_errors, snapshot, get_canaux), annule \
             (undo, seulement ses propres modifications sauf force) et enregistre (save_project, open_project).",
        )
    }
}
