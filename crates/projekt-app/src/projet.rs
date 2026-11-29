//! Projet ouvert : historique du graphe, fichier *.projekt, enregistrement automatique.

use std::path::{Path, PathBuf};

use projekt_graph::{Graph, History};

/// Projet d'exemple, chargé au premier lancement.
pub const DEMO: &str = include_str!("../../../examples/v3/demo.projekt");

pub struct Projet {
    pub history: History,
    pub chemin: Option<PathBuf>,
    /// Graphe tel qu'enregistré (ou ouvert) : référence de [`Projet::modifie`].
    enregistre: Graph,
    revision_enregistree: u64,
    revision_auto: u64,
}

impl Projet {
    pub fn depuis_graphe(graphe: Graph, chemin: Option<PathBuf>) -> Self {
        let r = graphe.revision();
        Self { enregistre: graphe.clone(), history: History::new(graphe), chemin, revision_enregistree: r, revision_auto: r }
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

    /// Ouvre `chemin`. S'il n'existe pas encore, crée le projet vide à ce chemin et l'écrit tout
    /// de suite : le fichier ouvert en argument existe dès le lancement, et l'enregistrement
    /// automatique l'entretient ensuite.
    pub fn ouvrir_ou_creer(chemin: &Path) -> Result<Self, String> {
        if chemin.exists() {
            return Self::ouvrir(chemin);
        }
        let mut p = Self::vide();
        p.enregistrer_sous(chemin)?;
        Ok(p)
    }

    pub fn enregistrer_sous(&mut self, chemin: &Path) -> Result<(), String> {
        ecrire(chemin, &self.history.graph().to_json())?;
        self.chemin = Some(chemin.to_path_buf());
        self.enregistre = self.history.graph().clone();
        self.revision_enregistree = self.enregistre.revision();
        Ok(())
    }

    /// Modifié depuis le dernier enregistrement ? Comparé sur le contenu (nœuds et liens) :
    /// annuler jusqu'à l'état enregistré rend un projet non modifié. La révision ne sert
    /// que de raccourci (même révision, même contenu).
    pub fn modifie(&self) -> bool {
        let g = self.history.graph();
        g.revision() != self.revision_enregistree
            && !(g.nodes().eq(self.enregistre.nodes())
                && g.links().eq(self.enregistre.links())
                && g.resolution() == self.enregistre.resolution()
                && g.ableton() == self.enregistre.ableton())
    }

    pub fn a_sauvegarder_auto(&self) -> bool {
        self.history.graph().revision() != self.revision_auto
    }

    /// Enregistrement automatique : écrit seulement la copie de session (jamais le fichier de
    /// l'utilisateur, qui n'est écrit que par Ctrl+S, `save_project` ou la création initiale),
    /// puis retient le chemin pour la prochaine ouverture.
    pub fn sauvegarde_auto(&mut self, config: &Configuration) -> Result<(), String> {
        ecrire(&config.autosave(), &self.history.graph().to_json())?;
        config.memoriser_chemin(self.chemin.as_deref());
        self.revision_auto = self.history.graph().revision();
        Ok(())
    }
}

/// Enregistre le document courant, dans `chemin` s'il est donné, sinon dans son fichier, et le
/// projet principal s'il a été modifié pendant qu'une scène est chargée. Renvoie le fichier écrit.
pub fn enregistrer_document(courant: &mut Projet, principal: &mut Option<Projet>, chemin: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(p) = principal.as_mut().filter(|p| p.modifie())
        && let Some(c) = p.chemin.clone()
    {
        p.enregistrer_sous(&c)?;
    }
    let cible = chemin
        .map(Path::to_path_buf)
        .or_else(|| courant.chemin.clone())
        .ok_or("le projet n'a pas de fichier : indiquer le chemin à enregistrer")?;
    courant.enregistrer_sous(&cible)?;
    Ok(cible)
}

/// Charge une scène à la place du document courant. Le projet principal (chemin, table des
/// scènes, noms de slots, autosave) est mis de côté dans `principal` au premier chargement et y
/// reste aux suivants : la scène ne le remplace pas. Le document courant devient le fichier de
/// la scène, et ses éditions s'enregistrent dans ce fichier.
pub fn poser_scene(courant: &mut Projet, principal: &mut Option<Projet>, graphe: Graph, chemin: PathBuf) {
    let mis_de_cote = match principal.take() {
        Some(p) => p,
        None => std::mem::replace(courant, Projet::vide()),
    };
    *principal = Some(mis_de_cote);
    *courant = Projet::depuis_graphe(graphe, Some(chemin));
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

    /// Dossier de configuration (préférences de mise à jour, session, bibliothèque...).
    pub fn dossier(&self) -> &Path {
        &self.dossier
    }

    /// Bibliothèque locale de composants (fichiers `*.projekt-comp`).
    pub fn composants(&self) -> PathBuf {
        self.dossier.join("composants")
    }

    pub fn autosave(&self) -> PathBuf {
        self.dossier.join("autosave.projekt")
    }

    fn fichier_chemin(&self) -> PathBuf {
        self.dossier.join("chemin.txt")
    }

    /// Mode d'aperçu mémorisé (nom brut du fichier, à valider par l'appelant).
    pub fn mode_apercu(&self) -> Option<String> {
        std::fs::read_to_string(self.dossier.join("apercu.txt")).ok()
    }

    /// Mise en page de l'interface mémorisée (largeur des panneaux...), par défaut au premier lancement.
    pub fn mise_en_page(&self) -> crate::mise_en_page::MiseEnPage {
        std::fs::read_to_string(self.dossier.join("interface.txt"))
            .map(|t| crate::mise_en_page::MiseEnPage::depuis_texte(&t))
            .unwrap_or_default()
    }

    pub fn memoriser_mise_en_page(
        &self,
        m: &crate::mise_en_page::MiseEnPage,
    ) -> Result<(), String> {
        ecrire(&self.dossier.join("interface.txt"), &m.vers_texte())
    }

    pub fn memoriser_mode_apercu(&self, nom: &str) -> Result<(), String> {
        ecrire(&self.dossier.join("apercu.txt"), nom)
    }

    /// Limite de cadence mémorisée ; `Synchro` au premier lancement ou si la valeur est inconnue.
    pub fn limite_cadence(&self) -> crate::cadence::Limite {
        std::fs::read_to_string(self.dossier.join("cadence.txt"))
            .ok()
            .and_then(|t| crate::cadence::Limite::depuis_cle(&t))
            .unwrap_or_default()
    }

    pub fn memoriser_limite_cadence(&self, limite: crate::cadence::Limite) -> Result<(), String> {
        ecrire(&self.dossier.join("cadence.txt"), limite.cle())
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
    /// Un enregistrement illisible (format d'une autre version, fichier abîmé) n'est pas
    /// écrasé : il est renommé en `autosave.invalide-<horodatage>.projekt`, l'exemple est
    /// chargé, et le message renvoyé est à afficher dans la barre d'état.
    pub fn charger_session(&self) -> (Projet, Option<String>) {
        let autosave = self.autosave();
        let erreur = match std::fs::read_to_string(&autosave) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Projet::demo(), None),
            Err(e) => e.to_string(),
            Ok(texte) => match Graph::from_json(&texte) {
                Ok(g) => {
                    let chemin = std::fs::read_to_string(self.fichier_chemin()).ok().map(PathBuf::from);
                    return (Projet::depuis_graphe(g, chemin), None);
                }
                Err(e) => e.to_string(),
            },
        };
        let horodatage = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let copie = self.dossier.join(format!("autosave.invalide-{horodatage}.projekt"));
        let message = match std::fs::rename(&autosave, &copie) {
            Ok(()) => format!(
                "session précédente illisible ({erreur}) : mise de côté dans {}, exemple chargé",
                copie.display()
            ),
            Err(e) => format!(
                "session précédente illisible ({erreur}) et impossible à mettre de côté ({e}) : exemple chargé"
            ),
        };
        (Projet::demo(), Some(message))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::master::Pilotage;
    use projekt_graph::{Ableton, Command, History, ParamValue};
    use projekt_link::Control;
    use std::collections::BTreeMap;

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
    fn un_chemin_inexistant_au_lancement_est_cree_une_fois_sans_ecriture_auto() {
        let d = dossier_temp("chemin-neuf");
        let chemin = d.join("sous").join("neuf.projekt");
        let c = Configuration::dans(d.join("config"));
        let mut p = Projet::ouvrir_ou_creer(&chemin).unwrap();
        assert!(chemin.exists(), "le fichier existe dès le lancement");
        assert_eq!(p.chemin.as_deref(), Some(chemin.as_path()));
        assert!(!p.modifie());
        let cree = std::fs::read_to_string(&chemin).unwrap();
        p.history.apply(Command::AddNode { kind: "texture.couleur".into(), position: [1.0, 2.0], nom: None }).unwrap();
        assert!(p.a_sauvegarder_auto());
        p.sauvegarde_auto(&c).unwrap();
        assert_eq!(std::fs::read_to_string(&chemin).unwrap(), cree, "l'auto-enregistrement ne touche pas le fichier de l'utilisateur");
        assert!(c.autosave().exists(), "la copie de session est écrite");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn l_auto_enregistrement_ne_modifie_jamais_le_fichier_ouvert() {
        let d = dossier_temp("auto-fichier-ouvert");
        std::fs::create_dir_all(&d).unwrap();
        let chemin = d.join("a.projekt");
        let original = Projet::demo().history.graph().to_json();
        std::fs::write(&chemin, &original).unwrap();
        let c = Configuration::dans(d.join("config"));
        let mut p = Projet::ouvrir(&chemin).unwrap();
        p.history.apply(Command::AddNode { kind: "texture.couleur".into(), position: [1.0, 2.0], nom: None }).unwrap();
        p.sauvegarde_auto(&c).unwrap();
        assert_eq!(std::fs::read_to_string(&chemin).unwrap(), original, "le fichier de l'utilisateur est intact");
        assert!(p.modifie(), "la modification reste non enregistrée");
        let (session, _) = c.charger_session();
        assert_eq!(session.history.graph(), p.history.graph(), "la session garde la modification");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn ctrl_s_et_save_project_ecrivent_le_fichier_ouvert() {
        let d = dossier_temp("ctrl-s");
        std::fs::create_dir_all(&d).unwrap();
        let chemin = d.join("a.projekt");
        std::fs::write(&chemin, "ancien contenu").unwrap();
        let mut courant = Projet::depuis_graphe(Projet::demo().history.graph().clone(), Some(chemin.clone()));
        courant.history.apply(Command::AddNode { kind: "texture.couleur".into(), position: [1.0, 2.0], nom: None }).unwrap();
        let mut principal = None;
        enregistrer_document(&mut courant, &mut principal, None).unwrap();
        assert_eq!(Projet::ouvrir(&chemin).unwrap().history.graph(), courant.history.graph());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn enregistrer_document_ecrit_le_chemin_donne_ou_celui_du_projet() {
        let d = dossier_temp("enregistrer-document");
        let mut courant = Projet::vide();
        let mut principal = None;
        assert!(enregistrer_document(&mut courant, &mut principal, None).is_err(), "sans fichier, un chemin est requis");
        let a = d.join("a.projekt");
        assert_eq!(enregistrer_document(&mut courant, &mut principal, Some(&a)).unwrap(), a);
        assert_eq!(courant.chemin.as_deref(), Some(a.as_path()));
        assert!(a.exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn la_session_est_rechargee_et_la_demo_sert_au_premier_lancement() {
        let d = dossier_temp("session");
        let c = Configuration::dans(d.clone());
        let (mut p, avertissement) = c.charger_session();
        assert!(avertissement.is_none());
        assert!(p.chemin.is_none());
        let id = p.history.apply(Command::AddNode { kind: "texture.couleur".into(), position: [1.0, 2.0], nom: None }).unwrap();
        assert!(p.a_sauvegarder_auto());
        p.sauvegarde_auto(&c).unwrap();
        assert!(!p.a_sauvegarder_auto());
        let (q, avertissement) = c.charger_session();
        assert!(avertissement.is_none());
        assert!(q.history.graph().node(id.created.unwrap()).is_some());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn une_session_illisible_est_mise_de_cote_et_signalee() {
        let d = dossier_temp("session-illisible");
        std::fs::create_dir_all(&d).unwrap();
        let c = Configuration::dans(d.clone());
        std::fs::write(c.autosave(), "{ format d'une autre version").unwrap();
        let (p, avertissement) = c.charger_session();
        assert!(avertissement.unwrap().contains("illisible"));
        assert_eq!(p.history.graph(), Projet::demo().history.graph());
        assert!(!c.autosave().exists());
        let copies: Vec<String> = std::fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("autosave.invalide-"))
            .collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(std::fs::read_to_string(d.join(&copies[0])).unwrap(), "{ format d'une autre version");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn annuler_jusqu_a_l_etat_enregistre_rend_non_modifie() {
        let d = dossier_temp("modifie");
        let chemin = d.join("a.projekt");
        let mut p = Projet::demo();
        p.enregistrer_sous(&chemin).unwrap();
        assert!(!p.modifie());
        let n = p.history.graph().nodes().find(|n| n.kind == "texture.mix").unwrap().id;
        p.history.apply(Command::SetParam { node: n, param: "facteur".into(), value: ParamValue::Float(0.25) }).unwrap();
        assert!(p.modifie());
        p.history.undo().unwrap();
        assert!(!p.modifie());
        // Un ajout annulé laisse le compteur d'identifiants avancé, mais le contenu est le même.
        p.history.apply(Command::AddNode { kind: "texture.couleur".into(), position: [0.0, 0.0], nom: None }).unwrap();
        assert!(p.modifie());
        p.history.undo().unwrap();
        assert!(!p.modifie());
        p.history.redo().unwrap();
        assert!(p.modifie());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn la_resolution_du_projet_compte_comme_une_modification() {
        let mut p = Projet::demo();
        // La démo, enregistrée avant le réglage, garde la résolution avec laquelle elle a été conçue.
        assert_eq!(p.history.graph().resolution(), projekt_graph::resolution::RESOLUTION_HISTORIQUE);
        assert_eq!(Projet::vide().history.graph().resolution(), projekt_graph::resolution::RESOLUTION_PROJET_DEFAUT);
        assert!(!p.modifie());
        p.history.apply(Command::SetResolution { resolution: [1920, 1080] }).unwrap();
        assert!(p.modifie());
        p.history.undo().unwrap();
        assert!(!p.modifie());
    }

    #[test]
    fn les_reglages_ableton_sont_enregistres_et_les_anciens_fichiers_se_chargent() {
        let d = dossier_temp("ableton");
        let chemin = d.join("a.projekt");
        // Un fichier d'avant les réglages Ableton (sans champ `ableton`) se charge tel quel.
        let ancien = Projet::demo();
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(&chemin, ancien.history.graph().to_json()).unwrap();
        let mut p = Projet::ouvrir(&chemin).unwrap();
        assert!(p.history.graph().ableton().est_vide());
        assert!(!p.modifie());

        let reglages = projekt_graph::Ableton {
            scenes: vec!["intro.projekt".into(), "drop.projekt".into()],
            noms_slots: [(1, "Kick".to_string())].into_iter().collect(),
        };
        p.history.apply(Command::SetAbleton { ableton: reglages.clone() }).unwrap();
        assert!(p.modifie(), "un réglage Ableton est une modification");
        p.enregistrer_sous(&chemin).unwrap();
        assert!(!p.modifie());
        let q = Projet::ouvrir(&chemin).unwrap();
        assert_eq!(q.history.graph().ableton(), &reglages);
        assert_eq!(q.history.graph().ableton().scene(2), Some("drop.projekt"));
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

    /// Graphe dont la table des scènes du projet principal est `scenes`.
    fn graphe_principal(scenes: &[&str]) -> Graph {
        let table = Ableton {
            scenes: scenes.iter().map(|s| s.to_string()).collect(),
            noms_slots: BTreeMap::from([(1, "Kick".to_string())]),
        };
        let mut h = History::new(Graph::new());
        h.apply(Command::SetAbleton { ableton: table }).unwrap();
        h.graph().clone()
    }

    fn scene_vide() -> Graph {
        Graph::new()
    }

    #[test]
    fn deux_chargements_de_scene_gardent_le_projet_principal() {
        let dossier = PathBuf::from("/projet");
        let mut courant = Projet::depuis_graphe(graphe_principal(&["scenes/intro.projekt", "scenes/drop.projekt"]), Some(dossier.join("principal.projekt")));
        let mut principal = None;

        poser_scene(&mut courant, &mut principal, scene_vide(), dossier.join("scenes/intro.projekt"));
        assert_eq!(courant.chemin, Some(dossier.join("scenes/intro.projekt")));
        let p = principal.as_ref().expect("projet principal mis de côté");
        assert_eq!(p.chemin, Some(dossier.join("principal.projekt")));
        assert_eq!(p.history.graph().ableton().scenes.len(), 2);

        // Deuxième chargement : la table et le chemin du principal sont ceux du premier.
        poser_scene(&mut courant, &mut principal, scene_vide(), dossier.join("scenes/drop.projekt"));
        assert_eq!(courant.chemin, Some(dossier.join("scenes/drop.projekt")));
        let p = principal.as_ref().unwrap();
        assert_eq!(p.chemin, Some(dossier.join("principal.projekt")));
        assert_eq!(p.history.graph().ableton().scenes, ["scenes/intro.projekt", "scenes/drop.projekt"]);
        assert_eq!(p.history.graph().ableton().noms_slots.get(&1).map(String::as_str), Some("Kick"));
        assert!(!p.modifie(), "le principal n'a pas été touché par les chargements");

        // La commande « scène » du Master reste valable après deux chargements.
        let mut pilotage = Pilotage::default();
        let effet = pilotage.traiter(
            Control::Scene(2),
            p.history.graph().ableton(),
            p.chemin.as_deref().and_then(Path::parent),
            false,
        );
        assert_eq!(effet, Some(crate::master::Effet::Scene { numero: 2, chemin: dossier.join("scenes/drop.projekt") }));
    }

    #[test]
    fn les_editions_pendant_une_scene_vont_dans_la_scene() {
        let dossier = PathBuf::from("/projet");
        let mut courant = Projet::depuis_graphe(graphe_principal(&["scenes/intro.projekt"]), Some(dossier.join("principal.projekt")));
        let mut principal = None;
        poser_scene(&mut courant, &mut principal, scene_vide(), dossier.join("scenes/intro.projekt"));

        courant
            .history
            .apply(Command::AddNode { kind: "texture.couleur".into(), position: [0.0, 0.0], nom: None })
            .unwrap();
        assert!(courant.modifie(), "l'édition est dans la scène");
        assert!(!principal.as_ref().unwrap().modifie(), "pas dans le projet principal");
        assert_eq!(courant.chemin, Some(dossier.join("scenes/intro.projekt")), "enregistrer écrit la scène");
    }
}
