//! Projet ouvert : historique du graphe, fichier *.projekt, enregistrement automatique.

use std::path::{Path, PathBuf};

use projekt_graph::{Graph, History};

/// Projet d'exemple, chargé au premier lancement.
pub const DEMO: &str = include_str!("../../../examples/v3/demo.projekt");

pub struct Projet {
    pub history: History,
    pub chemin: Option<PathBuf>,
    revision_enregistree: u64,
    revision_auto: u64,
}

impl Projet {
    pub fn depuis_graphe(graphe: Graph, chemin: Option<PathBuf>) -> Self {
        let r = graphe.revision();
        Self { history: History::new(graphe), chemin, revision_enregistree: r, revision_auto: r }
    }

    pub fn vide() -> Self {
        Self::depuis_graphe(Graph::new(), None)
    }

    pub fn demo() -> Self {
        Self::depuis_graphe(Graph::from_json(DEMO).expect("le projet d'exemple est valide"), None)
    }

    pub fn ouvrir(chemin: &Path) -> Result<Self, String> {
        let texte = std::fs::read_to_string(chemin).map_err(|e| format!("lecture de {} : {e}", chemin.display()))?;
        let g = Graph::from_json(&texte).map_err(|e| format!("{} : {e}", chemin.display()))?;
        Ok(Self::depuis_graphe(g, Some(chemin.to_path_buf())))
    }

    pub fn enregistrer_sous(&mut self, chemin: &Path) -> Result<(), String> {
        ecrire(chemin, &self.history.graph().to_json())?;
        self.chemin = Some(chemin.to_path_buf());
        self.revision_enregistree = self.history.graph().revision();
        Ok(())
    }

    /// Modifié depuis le dernier enregistrement ?
    pub fn modifie(&self) -> bool {
        self.history.graph().revision() != self.revision_enregistree
    }

    pub fn a_sauvegarder_auto(&self) -> bool {
        self.history.graph().revision() != self.revision_auto
    }

    pub fn sauvegarde_auto(&mut self, config: &Configuration) -> Result<(), String> {
        ecrire(&config.autosave(), &self.history.graph().to_json())?;
        config.memoriser_chemin(self.chemin.as_deref());
        self.revision_auto = self.history.graph().revision();
        Ok(())
    }
}

fn ecrire(chemin: &Path, contenu: &str) -> Result<(), String> {
    if let Some(parent) = chemin.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("création de {} : {e}", parent.display()))?;
    }
    // Écriture atomique : un plantage ne laisse jamais un fichier tronqué.
    let tmp = chemin.with_extension("projekt.tmp");
    std::fs::write(&tmp, contenu).map_err(|e| format!("écriture de {} : {e}", tmp.display()))?;
    std::fs::rename(&tmp, chemin).map_err(|e| format!("écriture de {} : {e}", chemin.display()))
}

/// Dossier de configuration de Projekt.
pub struct Configuration {
    dossier: PathBuf,
}

impl Configuration {
    pub fn standard() -> Self {
        Self { dossier: dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("projekt") }
    }

    pub fn dans(dossier: PathBuf) -> Self {
        Self { dossier }
    }

    pub fn autosave(&self) -> PathBuf {
        self.dossier.join("autosave.projekt")
    }

    fn fichier_chemin(&self) -> PathBuf {
        self.dossier.join("chemin.txt")
    }

    fn memoriser_chemin(&self, chemin: Option<&Path>) {
        let f = self.fichier_chemin();
        match chemin {
            Some(c) => {
                let _ = std::fs::write(f, c.to_string_lossy().as_bytes());
            }
            None => {
                let _ = std::fs::remove_file(f);
            }
        }
    }

    /// Recharge l'enregistrement automatique ; à défaut (premier lancement), l'exemple.
    pub fn charger_session(&self) -> Projet {
        if let Ok(texte) = std::fs::read_to_string(self.autosave())
            && let Ok(g) = Graph::from_json(&texte)
        {
            let chemin = std::fs::read_to_string(self.fichier_chemin()).ok().map(PathBuf::from);
            return Projet::depuis_graphe(g, chemin);
        }
        Projet::demo()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::{Command, ParamValue};

    fn dossier_temp(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-test-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn la_demo_est_valide_et_complete() {
        let p = Projet::demo();
        let g = p.history.graph();
        let kinds: Vec<&str> = g.nodes().map(|n| n.kind.as_str()).collect();
        for k in ["texture.bruit", "texture.shader", "texture.mix", "sortie.ecran"] {
            assert!(kinds.contains(&k), "{k} manquant");
        }
        assert_eq!(g.links().count(), 4);
    }

    #[test]
    fn enregistrer_puis_ouvrir_redonne_le_meme_graphe() {
        let d = dossier_temp("fichier");
        let chemin = d.join("a.projekt");
        let mut p = Projet::demo();
        let n = p.history.graph().nodes().find(|n| n.kind == "texture.mix").unwrap().id;
        p.history.apply(Command::SetParam { node: n, param: "facteur".into(), value: ParamValue::Float(0.25) }).unwrap();
        assert!(p.modifie());
        p.enregistrer_sous(&chemin).unwrap();
        assert!(!p.modifie());
        let q = Projet::ouvrir(&chemin).unwrap();
        assert_eq!(q.history.graph(), p.history.graph());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn la_session_est_rechargee_et_la_demo_sert_au_premier_lancement() {
        let d = dossier_temp("session");
        let c = Configuration::dans(d.clone());
        let mut p = c.charger_session();
        assert!(p.chemin.is_none());
        let id = p.history.apply(Command::AddNode { kind: "texture.couleur".into(), position: [1.0, 2.0], nom: None }).unwrap();
        assert!(p.a_sauvegarder_auto());
        p.sauvegarde_auto(&c).unwrap();
        assert!(!p.a_sauvegarder_auto());
        let q = c.charger_session();
        assert!(q.history.graph().node(id.created.unwrap()).is_some());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn un_fichier_invalide_est_refuse() {
        let d = dossier_temp("invalide");
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("x.projekt");
        std::fs::write(&f, "pas du json").unwrap();
        assert!(Projet::ouvrir(&f).is_err());
        let _ = std::fs::remove_dir_all(d);
    }
}
