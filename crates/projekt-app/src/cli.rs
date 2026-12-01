//! Ligne de commande : `--info`, `--snapshot <projet> <png> [--snapshot-position <noires>]`,
//! `--catalogue-json [fichier]` (catalogue des nœuds, sans fenêtre ni GPU), sinon l'interface.
//! `--sans-mcp` (ou PROJEKT_MCP=0) empêche le démarrage du serveur MCP intégré.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use projekt_engine::{Engine, new_headless};
use projekt_graph::{Graph, NodeId};
use projekt_mcp::Instant as SnapshotInstant;
use projekt_link::{LinkSnapshot, LinkState, TransportSnapshot};

use crate::gpu;

#[derive(Debug, PartialEq)]
pub enum Commande {
    Interface { projet: Option<PathBuf>, sans_mcp: bool, sans_mise_a_jour: bool },
    Info,
    /// `position` : position du transport Ableton simulé, en noires (absente : aucun état Ableton).
    Snapshot { projet: PathBuf, png: PathBuf, position: Option<f64> },
    /// Catalogue des types de nœuds en JSON : sur la sortie standard si `fichier` est absent.
    Catalogue { fichier: Option<PathBuf> },
    Aide,
    Version,
}

pub fn analyser(args: &[String]) -> Result<Commande, String> {
    // `--sans-mcp` vaut pour l'interface, où qu'il soit placé sur la ligne.
    let sans_mcp = args.iter().any(|a| a == "--sans-mcp");
    // De même pour `--sans-mise-a-jour` : pas de vérification de nouvelle version au démarrage.
    let sans_mise_a_jour = args.iter().any(|a| a == "--sans-mise-a-jour");
    let args: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--sans-mcp" && *a != "--sans-mise-a-jour")
        .collect();
    let mut it = args.into_iter();
    match it.next() {
        None => Ok(Commande::Interface { projet: None, sans_mcp, sans_mise_a_jour }),
        Some("--info") => Ok(Commande::Info),
        Some("--catalogue-json") => {
            let fichier = match it.next() {
                None => None,
                Some(f) if !f.starts_with('-') => Some(PathBuf::from(f)),
                Some(autre) => return Err(format!("option inconnue : {autre} (voir --aide)")),
            };
            match it.next() {
                None => Ok(Commande::Catalogue { fichier }),
                Some(_) => Err(USAGE_CATALOGUE.into()),
            }
        }
        Some("--aide" | "--help" | "-h") => Ok(Commande::Aide),
        Some("--version" | "-V") => Ok(Commande::Version),
        Some("--snapshot") => {
            let (Some(p), Some(o)) = (it.next(), it.next()) else {
                return Err(USAGE_SNAPSHOT.into());
            };
            let position = match it.next() {
                None => None,
                Some("--snapshot-position") => Some(position_analysee(it.next())?),
                Some(autre) => return Err(format!("option inconnue : {autre} (voir --aide)")),
            };
            Ok(Commande::Snapshot { projet: p.into(), png: o.into(), position })
        }
        Some(o) if o.starts_with('-') => Err(format!("option inconnue : {o} (voir --aide)")),
        Some(chemin) => Ok(Commande::Interface { projet: Some(chemin.into()), sans_mcp, sans_mise_a_jour }),
    }
}

const USAGE_CATALOGUE: &str = "usage : projekt --catalogue-json [fichier.json]";

const USAGE_SNAPSHOT: &str = "usage : projekt --snapshot <projet.projekt> <sortie.png> [--snapshot-position <noires>]";

/// Position passée à `--snapshot-position` : un nombre de noires fini et positif ou nul.
fn position_analysee(valeur: Option<&str>) -> Result<f64, String> {
    let erreur = || "--snapshot-position attend une position en noires (nombre positif ou nul)".to_string();
    let v: f64 = valeur.ok_or_else(erreur)?.parse().map_err(|_| erreur())?;
    if v.is_finite() && v >= 0.0 { Ok(v) } else { Err(erreur()) }
}

const AIDE: &str = "Projekt, création visuelle temps réel

Usage :
  projekt [projet.projekt]                   ouvre l'interface
  projekt --info                             affiche l'adaptateur GPU choisi, puis quitte
  projekt --snapshot <projet> <sortie.png> [--snapshot-position <noires>]
                                             rend la sortie sans fenêtre, puis quitte ;
                                             avec --snapshot-position, le transport Ableton
                                             simulé est arrêté à cette position (en noires)
  projekt --catalogue-json [fichier.json]    écrit le catalogue de tous les types de nœuds (JSON)
                                             sur la sortie standard ou dans le fichier, puis quitte
                                             (aucune fenêtre, aucun GPU)
  --sans-mcp                                 ne démarre pas le serveur MCP (127.0.0.1:47811)
  --sans-mise-a-jour                         ne cherche pas de nouvelle version au démarrage
  --version                                  affiche la version, puis quitte

Environnement : PROJEKT_BACKEND=vulkan|dx12|metal|gl force le backend graphique.
                PROJEKT_MCP=0 désactive le serveur MCP ; PROJEKT_MCP_PORT change son port.
                PROJEKT_MISE_A_JOUR=0 désactive la vérification des mises à jour ;
                PROJEKT_MISE_A_JOUR_URL change l'adresse du manifeste (voir docs/mises-a-jour.md).";

/// Exécute la commande et renvoie le code de sortie du processus.
pub fn lancer(args: Vec<String>) -> i32 {
    let cmd = match analyser(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let r = match cmd {
        Commande::Aide => {
            println!("{AIDE}");
            Ok(())
        }
        Commande::Version => {
            println!("Projekt {}", crate::version());
            Ok(())
        }
        Commande::Info => info(),
        Commande::Snapshot { projet, png, position } => snapshot(&projet, &png, position),
        Commande::Catalogue { fichier } => catalogue(fichier.as_deref()),
        Commande::Interface { projet, sans_mcp, sans_mise_a_jour } => {
            let variable = std::env::var(crate::mcp::VARIABLE_ACTIVATION).ok();
            let maj = std::env::var(crate::mise_a_jour::VARIABLE_ACTIVATION).ok();
            let sans_maj = sans_mise_a_jour || maj.as_deref().map(str::trim) == Some("0");
            crate::app::lancer(projet, crate::mcp::demande_active(sans_mcp, variable.as_deref()), sans_maj)
        }
    };
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("erreur : {e}");
            1
        }
    }
}

fn info() -> Result<(), String> {
    let h = new_headless().map_err(|e| e.to_string())?;
    println!("{}", gpu::description(&h.info));
    Ok(())
}

/// Écrit le catalogue des types de nœuds (même source que l'outil MCP `describe_capabilities`).
/// Ne crée ni fenêtre ni moteur GPU : le registre suffit.
fn catalogue(fichier: Option<&Path>) -> Result<(), String> {
    let texte = serde_json::to_string_pretty(&projekt_mcp::catalog_json(crate::version(), crate::catalogue::description))
        .map_err(|e| format!("catalogue : {e}"))?;
    match fichier {
        None => println!("{texte}"),
        Some(chemin) => {
            std::fs::write(chemin, format!("{texte}\n")).map_err(|e| format!("écriture de {} : {e}", chemin.display()))?;
            println!("{} écrit", chemin.display());
        }
    }
    Ok(())
}

/// Nombre d'images évaluées avant de lire le résultat d'un `--snapshot` : les nœuds à état
/// (rétroaction) ont ainsi le temps de s'établir. La dernière image est à l'instant demandé.
pub const IMAGES_SNAPSHOT: u32 = 30;

/// Rend le premier nœud `output.screen` du projet, sans fenêtre, à l'instant `temps`, après
/// [`IMAGES_SNAPSHOT`] images (à 30 images par seconde, la dernière à `temps`).
pub fn rendre(graphe: &Graph, temps: f32) -> Result<image::RgbaImage, String> {
    rendre_depuis(graphe, temps, None)
}

/// Comme [`rendre`], avec le dossier du fichier projet (base des chemins relatifs des
/// nœuds image et vidéo).
pub fn rendre_depuis(graphe: &Graph, temps: f32, dossier: Option<&Path>) -> Result<image::RgbaImage, String> {
    rendre_images_depuis(graphe, temps, IMAGES_SNAPSHOT, dossier)
}

/// Comme [`rendre`], avec `images` images évaluées (au moins une) au rythme de 30 par seconde.
pub fn rendre_images(graphe: &Graph, temps: f32, images: u32) -> Result<image::RgbaImage, String> {
    rendre_images_depuis(graphe, temps, images, None)
}

/// Comme [`rendre_images`], avec le dossier du fichier projet.
pub fn rendre_images_depuis(graphe: &Graph, temps: f32, images: u32, dossier: Option<&Path>) -> Result<image::RgbaImage, String> {
    rendre_images_avec(graphe, None, temps, images, dossier, None)
}

/// Comme [`rendre`], avec le transport Ableton arrêté à la position `position` (en noires) :
/// les nœuds `ableton.*` lisent cet état simulé, comme pendant une session Live.
///
/// Le temps du projet vaut la position converti en secondes au tempo simulé ([`BPM_SNAPSHOT`]) :
/// les nœuds vidéo en mode calé cherchent ainsi la même position que le transport.
pub fn rendre_a_position(graphe: &Graph, position: f64, dossier: Option<&Path>) -> Result<image::RgbaImage, String> {
    rendre_cadrage(graphe, None, SnapshotInstant::Position(position), dossier)
}

/// Rend `noeud` (ou la sortie du projet si `None`) à l'instant `moment`, comme `--snapshot` et
/// `--snapshot-position`, dans un moteur à part : l'état visible (nœuds temporels, rétroaction,
/// transport) n'est pas touché. Une position donne un transport Ableton arrêté, et le temps du
/// projet s'en déduit au tempo simulé.
pub fn rendre_cadrage(
    graphe: &Graph,
    noeud: Option<NodeId>,
    moment: SnapshotInstant,
    dossier: Option<&Path>,
) -> Result<image::RgbaImage, String> {
    match moment {
        SnapshotInstant::Time(t) => rendre_images_avec(graphe, noeud, t, IMAGES_SNAPSHOT, dossier, None),
        SnapshotInstant::Position(p) => {
            let temps = (p * 60.0 / BPM_SNAPSHOT) as f32;
            rendre_images_avec(graphe, noeud, temps, IMAGES_SNAPSHOT, dossier, Some(transport_arrete(p)))
        }
    }
}

/// Tempo du transport simulé par `--snapshot-position`.
const BPM_SNAPSHOT: f64 = 120.0;

/// Délai maximal d'attente de la première image d'une vidéo avant un `--snapshot`.
pub const DELAI_PREMIERE_IMAGE: Duration = Duration::from_secs(10);

/// État Ableton simulé : transport arrêté à `position` (noires), donc sans extrapolation, et
/// aucune note ni macro. Un rendu à une position donnée est ainsi déterministe.
fn transport_arrete(position: f64) -> LinkSnapshot {
    let mut state = LinkState::default();
    state.transport = TransportSnapshot {
        playing: false,
        bpm: BPM_SNAPSHOT as f32,
        beats: position,
        num: 4,
        den: 4,
        received_at: None,
    };
    LinkSnapshot { state, at: Instant::now() }
}

fn rendre_images_avec(
    graphe: &Graph,
    noeud: Option<NodeId>,
    temps: f32,
    images: u32,
    dossier: Option<&Path>,
    ableton: Option<LinkSnapshot>,
) -> Result<image::RgbaImage, String> {
    let sortie = match noeud {
        Some(n) if graphe.node(n).is_some() => n,
        Some(n) => return Err(format!("nœud {} introuvable", n.0)),
        None => {
            graphe
                .nodes()
                .find(|n| n.kind == "output.screen")
                .ok_or("le projet n'a pas de nœud output.screen")?
                .id
        }
    };
    let h = new_headless().map_err(|e| e.to_string())?;
    let mut moteur = Engine::new(h.device, h.queue);
    moteur.set_project_folder(dossier);
    moteur.set_ableton(ableton);
    let images = images.max(1);
    for k in (0..images).rev() {
        let t = temps - k as f32 / 30.0;
        moteur.evaluate(graphe, t, &[sortie]).map_err(|e| e.to_string())?;
    }
    // Une vidéo décode dans son propre fil : tant que sa première image n'est pas arrivée, le
    // rendu serait noir. On réévalue au même instant jusqu'à ce qu'elle soit prête, avec un
    // délai maximal.
    let debut = Instant::now();
    loop {
        let attente: Vec<String> = moteur
            .awaiting_data()
            .into_iter()
            .filter_map(|id| graphe.nodes().find(|n| n.id == id).map(|n| n.name.clone()))
            .collect();
        if attente.is_empty() {
            break;
        }
        if debut.elapsed() >= DELAI_PREMIERE_IMAGE {
            for nom in &attente {
                eprintln!(
                    "avertissement : nœud « {nom} » : première image non décodée après {} s, le rendu peut être noir",
                    DELAI_PREMIERE_IMAGE.as_secs()
                );
            }
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        moteur.evaluate(graphe, temps, &[sortie]).map_err(|e| e.to_string())?;
    }
    // Un nœud en erreur (fichier vidéo absent, entrée audio fermée...) ne bloque pas le rendu :
    // le moteur garde sa dernière image (ou une image transparente) et le nœud reste signalé
    // sur stderr, comme sur son panneau. Un projet peut ainsi se rendre avec un repli.
    for n in graphe.nodes() {
        if let Some(e) = moteur.error(n.id) {
            eprintln!("avertissement : nœud « {} » en erreur : {e}", n.name);
        }
    }
    moteur.read_rgba8(sortie).map_err(|e| e.to_string())
}

fn snapshot(projet: &Path, png: &Path, position: Option<f64>) -> Result<(), String> {
    let texte = std::fs::read_to_string(projet).map_err(|e| format!("lecture de {} : {e}", projet.display()))?;
    let graphe = Graph::from_json(&texte).map_err(|e| format!("{} : {e}", projet.display()))?;
    let img = match position {
        Some(p) => rendre_a_position(&graphe, p, projet.parent())?,
        None => rendre_depuis(&graphe, 1.0, projet.parent())?,
    };
    img.save(png).map_err(|e| format!("écriture de {} : {e}", png.display()))?;
    println!("{} écrit ({}x{})", png.display(), img.width(), img.height());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn les_options_sont_analysees() {
        assert_eq!(analyser(&a(&[])), Ok(Commande::Interface { projet: None, sans_mcp: false, sans_mise_a_jour: false }));
        assert_eq!(analyser(&a(&["--sans-mcp"])), Ok(Commande::Interface { projet: None, sans_mcp: true, sans_mise_a_jour: false }));
        assert_eq!(
            analyser(&a(&["--sans-mcp", "x.projekt"])),
            Ok(Commande::Interface { projet: Some("x.projekt".into()), sans_mcp: true, sans_mise_a_jour: false })
        );
        assert_eq!(
            analyser(&a(&["x.projekt", "--sans-mise-a-jour"])),
            Ok(Commande::Interface { projet: Some("x.projekt".into()), sans_mcp: false, sans_mise_a_jour: true })
        );
        assert_eq!(analyser(&a(&["--version"])), Ok(Commande::Version));
        assert_eq!(analyser(&a(&["--info"])), Ok(Commande::Info));
        assert_eq!(
            analyser(&a(&["--snapshot", "p.projekt", "o.png"])),
            Ok(Commande::Snapshot { projet: "p.projekt".into(), png: "o.png".into(), position: None })
        );
        assert!(analyser(&a(&["--snapshot", "p.projekt"])).is_err());
        assert!(analyser(&a(&["--bidon"])).is_err());
        assert_eq!(analyser(&a(&["x.projekt"])), Ok(Commande::Interface { projet: Some("x.projekt".into()), sans_mcp: false, sans_mise_a_jour: false }));
    }

    #[test]
    fn le_catalogue_json_s_analyse() {
        assert_eq!(analyser(&a(&["--catalogue-json"])), Ok(Commande::Catalogue { fichier: None }));
        assert_eq!(
            analyser(&a(&["--catalogue-json", "cat.json"])),
            Ok(Commande::Catalogue { fichier: Some("cat.json".into()) })
        );
        assert!(analyser(&a(&["--catalogue-json", "a.json", "b.json"])).is_err());
        assert!(analyser(&a(&["--catalogue-json", "--sans-mcp-bidon"])).is_err());
    }

    #[test]
    fn le_catalogue_ecrit_un_json_valide_non_vide() {
        let dossier = std::env::temp_dir().join(format!("projekt-catalogue-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let fichier = dossier.join("catalogue.json");
        assert_eq!(lancer(a(&["--catalogue-json", fichier.to_str().unwrap()])), 0);
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&fichier).unwrap()).unwrap();
        let types = v["node_types"].as_array().expect("node_types");
        assert!(types.len() > 40, "{} types", types.len());
        for t in types {
            assert!(t["id"].as_str().is_some_and(|id| !id.is_empty()), "kind manquant : {t}");
            assert!(t["label"].is_string() && t["category"].is_string(), "{t}");
        }
        let _ = std::fs::remove_dir_all(&dossier);
    }

    #[test]
    fn la_position_ableton_se_lit_et_se_valide() {
        assert_eq!(
            analyser(&a(&["--snapshot", "p.projekt", "o.png", "--snapshot-position", "12.5"])),
            Ok(Commande::Snapshot { projet: "p.projekt".into(), png: "o.png".into(), position: Some(12.5) })
        );
        assert!(analyser(&a(&["--snapshot", "p.projekt", "o.png", "--snapshot-position"])).is_err());
        assert!(analyser(&a(&["--snapshot", "p.projekt", "o.png", "--snapshot-position", "-1"])).is_err());
        assert!(analyser(&a(&["--snapshot", "p.projekt", "o.png", "--snapshot-position", "x"])).is_err());
        assert!(analyser(&a(&["--snapshot", "p.projekt", "o.png", "--bidon"])).is_err());
    }

    #[test]
    fn l_exemple_pendules_ableton_rend_a_une_position_non_nulle() {
        let g = Graph::from_json(include_str!("../../../examples/v3/pendules-ableton.projekt")).unwrap();
        let img = match rendre_a_position(&g, 300.0, None) {
            Ok(img) => img,
            Err(e) if std::env::var("PROJEKT_SANS_GPU").is_ok_and(|v| v == "1") => {
                eprintln!("test sauté (PROJEKT_SANS_GPU=1) : {e}");
                return;
            }
            Err(e) => panic!("rendu impossible ({e}) ; définir PROJEKT_SANS_GPU=1 pour sauter ce test"),
        };
        assert!(img.pixels().any(|p| p.0[..3] != [0, 0, 0]));
    }

    #[test]
    fn l_exemple_retroaction_montre_des_trainees() {
        let g = Graph::from_json(include_str!("../../../examples/v3/retroaction.projekt")).unwrap();
        let (unique, trainees) = match (rendre_images(&g, 1.0, 1), rendre(&g, 1.0)) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(e), _) | (_, Err(e)) if std::env::var("PROJEKT_SANS_GPU").is_ok_and(|v| v == "1") => {
                eprintln!("test sauté (PROJEKT_SANS_GPU=1) : {e}");
                return;
            }
            (Err(e), _) | (_, Err(e)) => panic!("rendu impossible ({e})"),
        };
        let allumes = |img: &image::RgbaImage| img.pixels().filter(|p| p.0[0] as u32 + p.0[1] as u32 + p.0[2] as u32 > 120).count();
        assert!(allumes(&trainees) > 2 * allumes(&unique).max(1), "{} contre {}", allumes(&trainees), allumes(&unique));
    }

    /// Un projet vidéo se rend sans fenêtre : le `--snapshot` attend la première image du décodeur
    /// (au lieu de rendre noir), en mode libre comme en mode calé.
    #[test]
    fn un_snapshot_de_video_rend_la_video() {
        let dossier = std::env::temp_dir().join(format!("projekt-snapshot-video-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let mp4 = dossier.join("mire.mp4");
        let ffmpeg = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25"])
            .args(["-t", "2", "-c:v", "mpeg4", "-pix_fmt", "yuv420p"])
            .arg(&mp4)
            .status();
        if !ffmpeg.is_ok_and(|s| s.success()) {
            eprintln!("test sauté : ffmpeg indisponible");
            return;
        }
        for mode in [0, 1] {
            let json = format!(
                r#"{{"version":2,"next_id":3,"nodes":{{"1":{{"id":1,"kind":"texture.video","name":"Vidéo","position":[0.0,0.0],"params":{{"file":{{"Text":"{}"}},"time_mode":{{"Int":{mode}}},"playing":{{"Bool":true}}}}}},"2":{{"id":2,"kind":"output.screen","name":"Sortie","position":[300.0,0.0],"params":{{}}}}}},"links":[{{"from":{{"node":1,"port":"output"}},"to":{{"node":2,"port":"input"}}}}],"resolution":[320,180]}}"#,
                mp4.display()
            );
            let g = Graph::from_json(&json).unwrap();
            let img = match rendre_depuis(&g, 1.0, None) {
                Ok(img) => img,
                Err(e) if std::env::var("PROJEKT_SANS_GPU").is_ok_and(|v| v == "1") => {
                    eprintln!("test sauté (PROJEKT_SANS_GPU=1) : {e}");
                    return;
                }
                Err(e) => panic!("rendu impossible ({e}) ; définir PROJEKT_SANS_GPU=1 pour sauter ce test"),
            };
            assert!(img.pixels().any(|p| p.0[..3] != [0, 0, 0]), "mode {mode} : image noire");
        }
        let _ = std::fs::remove_dir_all(&dossier);
    }

    #[test]
    fn la_demo_se_rend_sans_fenetre() {
        let g = Graph::from_json(crate::projet::DEMO).unwrap();
        let img = match rendre(&g, 1.0) {
            Ok(img) => img,
            Err(e) if std::env::var("PROJEKT_SANS_GPU").is_ok_and(|v| v == "1") => {
                eprintln!("test sauté (PROJEKT_SANS_GPU=1) : {e}");
                return;
            }
            Err(e) => panic!("rendu impossible ({e}) ; définir PROJEKT_SANS_GPU=1 pour sauter ce test"),
        };
        assert_eq!((img.width(), img.height()), (1280, 720));
        assert!(img.pixels().any(|p| p.0[..3] != [0, 0, 0]));
    }
}
