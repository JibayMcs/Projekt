//! Ligne de commande : `--info`, `--snapshot <projet> <png>`, sinon l'interface.
//! `--sans-mcp` (ou PROJEKT_MCP=0) empêche le démarrage du serveur MCP intégré.

use std::path::{Path, PathBuf};

use projekt_engine::{Engine, creer_headless};
use projekt_graph::Graph;

use crate::gpu;

#[derive(Debug, PartialEq, Eq)]
pub enum Commande {
    Interface { projet: Option<PathBuf>, sans_mcp: bool },
    Info,
    Snapshot { projet: PathBuf, png: PathBuf },
    Aide,
    Version,
}

pub fn analyser(args: &[String]) -> Result<Commande, String> {
    // `--sans-mcp` vaut pour l'interface, où qu'il soit placé sur la ligne.
    let sans_mcp = args.iter().any(|a| a == "--sans-mcp");
    let args: Vec<&str> = args.iter().map(String::as_str).filter(|a| *a != "--sans-mcp").collect();
    let mut it = args.into_iter();
    match it.next() {
        None => Ok(Commande::Interface { projet: None, sans_mcp }),
        Some("--info") => Ok(Commande::Info),
        Some("--aide" | "--help" | "-h") => Ok(Commande::Aide),
        Some("--version" | "-V") => Ok(Commande::Version),
        Some("--snapshot") => match (it.next(), it.next()) {
            (Some(p), Some(o)) => Ok(Commande::Snapshot { projet: p.into(), png: o.into() }),
            _ => Err("usage : projekt --snapshot <projet.projekt> <sortie.png>".into()),
        },
        Some(o) if o.starts_with('-') => Err(format!("option inconnue : {o} (voir --aide)")),
        Some(chemin) => Ok(Commande::Interface { projet: Some(chemin.into()), sans_mcp }),
    }
}

const AIDE: &str = "Projekt, création visuelle temps réel

Usage :
  projekt [projet.projekt]                   ouvre l'interface
  projekt --info                             affiche l'adaptateur GPU choisi, puis quitte
  projekt --snapshot <projet> <sortie.png>   rend la sortie sans fenêtre, puis quitte
  --sans-mcp                                 ne démarre pas le serveur MCP (127.0.0.1:47811)

Environnement : PROJEKT_BACKEND=vulkan|dx12|metal|gl force le backend graphique.
                PROJEKT_MCP=0 désactive le serveur MCP ; PROJEKT_MCP_PORT change son port.";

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
        Commande::Snapshot { projet, png } => snapshot(&projet, &png),
        Commande::Interface { projet, sans_mcp } => {
            let variable = std::env::var(crate::mcp::VARIABLE_ACTIVATION).ok();
            crate::app::lancer(projet, crate::mcp::demande_active(sans_mcp, variable.as_deref()))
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
    let h = creer_headless().map_err(|e| e.to_string())?;
    println!("{}", gpu::description(&h.info));
    Ok(())
}

/// Nombre d'images évaluées avant de lire le résultat d'un `--snapshot` : les nœuds à état
/// (rétroaction) ont ainsi le temps de s'établir. La dernière image est à l'instant demandé.
pub const IMAGES_SNAPSHOT: u32 = 30;

/// Rend le premier nœud `sortie.ecran` du projet, sans fenêtre, à l'instant `temps`, après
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
    let sortie = graphe
        .nodes()
        .find(|n| n.kind == "sortie.ecran")
        .ok_or("le projet n'a pas de nœud sortie.ecran")?
        .id;
    let h = creer_headless().map_err(|e| e.to_string())?;
    let mut moteur = Engine::new(h.device, h.queue);
    moteur.set_dossier_projet(dossier);
    let images = images.max(1);
    for k in (0..images).rev() {
        let t = temps - k as f32 / 30.0;
        moteur.evaluate(graphe, t, &[sortie]).map_err(|e| e.to_string())?;
    }
    for n in graphe.nodes() {
        if let Some(e) = moteur.erreur(n.id) {
            return Err(format!("nœud « {} » en erreur : {e}", n.nom));
        }
    }
    moteur.read_rgba8(sortie).map_err(|e| e.to_string())
}

fn snapshot(projet: &Path, png: &Path) -> Result<(), String> {
    let texte = std::fs::read_to_string(projet).map_err(|e| format!("lecture de {} : {e}", projet.display()))?;
    let graphe = Graph::from_json(&texte).map_err(|e| format!("{} : {e}", projet.display()))?;
    let img = rendre_depuis(&graphe, 1.0, projet.parent())?;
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
        assert_eq!(analyser(&a(&[])), Ok(Commande::Interface { projet: None, sans_mcp: false }));
        assert_eq!(analyser(&a(&["--sans-mcp"])), Ok(Commande::Interface { projet: None, sans_mcp: true }));
        assert_eq!(
            analyser(&a(&["--sans-mcp", "x.projekt"])),
            Ok(Commande::Interface { projet: Some("x.projekt".into()), sans_mcp: true })
        );
        assert_eq!(analyser(&a(&["--info"])), Ok(Commande::Info));
        assert_eq!(
            analyser(&a(&["--snapshot", "p.projekt", "o.png"])),
            Ok(Commande::Snapshot { projet: "p.projekt".into(), png: "o.png".into() })
        );
        assert!(analyser(&a(&["--snapshot", "p.projekt"])).is_err());
        assert!(analyser(&a(&["--bidon"])).is_err());
        assert_eq!(analyser(&a(&["x.projekt"])), Ok(Commande::Interface { projet: Some("x.projekt".into()), sans_mcp: false }));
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
