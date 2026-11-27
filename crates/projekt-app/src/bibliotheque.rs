//! Composants enregistrés dans des fichiers `*.projekt-comp`, et bibliothèque locale (un
//! dossier de la configuration, voir `Configuration::composants`). Importer construit un
//! lot de commandes (`FichierComposant::commande_importer`) : une seule annulation.

use std::path::{Path, PathBuf};

use projekt_graph::{FichierComposant, Graph, NodeId, composant};

/// Composant de la bibliothèque : nom affiché et fichier.
#[derive(Debug, Clone, PartialEq)]
pub struct Entree {
    pub nom: String,
    pub chemin: PathBuf,
}

/// Écrit le composant `c` dans le fichier `chemin` (extension `.projekt-comp` ajoutée au besoin).
pub fn exporter(g: &Graph, c: NodeId, chemin: &Path) -> Result<PathBuf, String> {
    let fichier = g.exporter_composant(c).map_err(|e| e.to_string())?;
    let mut chemin = chemin.to_path_buf();
    if chemin.extension().is_none_or(|e| e != composant::EXTENSION) {
        let nom = format!("{}.{}", chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), composant::EXTENSION);
        chemin.set_file_name(nom);
    }
    if let Some(parent) = chemin.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("création de {} : {e}", parent.display()))?;
    }
    std::fs::write(&chemin, fichier.vers_json()).map_err(|e| format!("écriture de {} : {e}", chemin.display()))?;
    Ok(chemin)
}

/// Enregistre le composant `c` dans la bibliothèque `dossier`, sous son nom (caractères
/// interdits dans un nom de fichier remplacés). Un fichier existant du même nom est remplacé.
pub fn enregistrer_dans(g: &Graph, c: NodeId, dossier: &Path) -> Result<PathBuf, String> {
    let nom = g.node(c).map(|n| n.nom.clone()).unwrap_or_default();
    exporter(g, c, &dossier.join(nom_de_fichier(&nom)))
}

/// Lit un fichier de composant.
pub fn lire(chemin: &Path) -> Result<FichierComposant, String> {
    let texte = std::fs::read_to_string(chemin).map_err(|e| format!("lecture de {} : {e}", chemin.display()))?;
    FichierComposant::depuis_json(&texte).map_err(|e| format!("{} : {e}", chemin.display()))
}

/// Composants de la bibliothèque, triés par nom (les fichiers illisibles sont ignorés).
pub fn lister(dossier: &Path) -> Vec<Entree> {
    let Ok(it) = std::fs::read_dir(dossier) else { return vec![] };
    let mut v: Vec<Entree> = it
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == composant::EXTENSION))
        .filter_map(|p| lire(&p).ok().map(|f| Entree { nom: f.nom().to_string(), chemin: p }))
        .collect();
    v.sort_by(|a, b| a.nom.to_lowercase().cmp(&b.nom.to_lowercase()).then(a.chemin.cmp(&b.chemin)));
    v
}

fn nom_de_fichier(nom: &str) -> String {
    let propre: String = nom.trim().chars().map(|c| if c.is_alphanumeric() || " -_.".contains(c) { c } else { '_' }).collect();
    if propre.trim_matches('.').is_empty() { "composant".into() } else { propre }
}

#[cfg(test)]
mod tests {
    use projekt_graph::{Command, History};

    use super::*;

    #[test]
    fn un_composant_enregistre_dans_la_bibliotheque_se_reimporte() {
        let dossier = std::env::temp_dir().join(format!("projekt-bibliotheque-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dossier);
        let mut h = History::new(Graph::new());
        let b = h.apply(Command::AddNode { kind: "texture.bruit".into(), position: [0.0, 0.0], nom: None }).unwrap().created.unwrap();
        let f = h.apply(Command::AddNode { kind: "texture.flou".into(), position: [200.0, 0.0], nom: None }).unwrap().created.unwrap();
        h.apply(Command::Connect { from: (b, "sortie".into()), to: (f, "entree".into()) }).unwrap();
        let c = h.apply(Command::Group { nodes: vec![f], nom: Some("Flou doux / v2".into()) }).unwrap().created.unwrap();
        let chemin = enregistrer_dans(h.graph(), c, &dossier).unwrap();
        assert_eq!(chemin.extension().unwrap(), "projekt-comp");
        assert_eq!(chemin.file_name().unwrap().to_string_lossy(), "Flou doux _ v2.projekt-comp");
        // Un fichier étranger dans le dossier est ignoré.
        std::fs::write(dossier.join("autre.projekt-comp"), "pas du json").unwrap();
        let liste = lister(&dossier);
        assert_eq!(liste, vec![Entree { nom: "Flou doux / v2".into(), chemin: chemin.clone() }]);
        // Import dans un autre projet : un seul pas d'annulation.
        let fichier = lire(&chemin).unwrap();
        let mut autre = History::new(Graph::new());
        let (cmd, nouveau) = fichier.commande_importer(autre.graph(), [10.0, 20.0], None).unwrap();
        autre.apply(cmd).unwrap();
        assert!(autre.graph().est_composant(nouveau));
        assert_eq!(autre.graph().entrees_de(nouveau), h.graph().entrees_de(c));
        autre.undo().unwrap();
        assert_eq!(autre.graph().nodes().count(), 0);
        let _ = std::fs::remove_dir_all(&dossier);
    }
}
