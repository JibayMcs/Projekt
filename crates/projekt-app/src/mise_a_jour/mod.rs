//! Mise à jour automatique : vérification d'une nouvelle version au démarrage (fil d'arrière-plan,
//! jamais bloquant), puis téléchargement, vérification (taille, SHA-256, signature ed25519) et
//! installation sur place. Voir `docs/mises-a-jour.md`.
//!
//! La logique est sans interface : [`Controleur`] est interrogé à chaque image par l'application,
//! qui affiche le bandeau, les notes et la progression.

pub mod installation;
pub mod manifeste;
pub mod reseau;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

pub use manifeste::Manifeste;
pub use reseau::{Etape, Progression};

/// Adresse du manifeste publié par la CI.
pub const URL_MANIFESTE: &str = "https://projekt.jibaymcs.fr/mises-a-jour/latest.json";
/// Variable d'environnement qui remplace l'adresse du manifeste.
pub const VARIABLE_URL: &str = "PROJEKT_MISE_A_JOUR_URL";
/// `PROJEKT_MISE_A_JOUR=0` désactive la vérification au démarrage (comme `--sans-mise-a-jour`).
pub const VARIABLE_ACTIVATION: &str = "PROJEKT_MISE_A_JOUR";
/// Page de téléchargement ouverte quand l'installation sur place est impossible.
pub const PAGE_PAR_DEFAUT: &str = "https://projekt.jibaymcs.fr/nouveautes/";

const FICHIER_PREFERENCES: &str = "mises-a-jour.txt";

/// Préférences de mise à jour, mémorisées dans le dossier de configuration de Projekt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preferences {
    /// Vérifier les mises à jour au démarrage (activé par défaut).
    pub verifier: bool,
    /// Version que l'utilisateur a choisi d'ignorer.
    pub ignoree: Option<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self { verifier: true, ignoree: None }
    }
}

impl Preferences {
    pub fn depuis_texte(texte: &str) -> Self {
        let mut p = Self::default();
        for ligne in texte.lines() {
            match ligne.split_once('=').map(|(c, v)| (c.trim(), v.trim())) {
                Some(("verifier", v)) => p.verifier = v != "0",
                Some(("ignoree", v)) if !v.is_empty() => p.ignoree = Some(v.to_string()),
                _ => {}
            }
        }
        p
    }

    pub fn vers_texte(&self) -> String {
        format!("verifier={}\nignoree={}\n", u8::from(self.verifier), self.ignoree.as_deref().unwrap_or(""))
    }

    pub fn charger(dossier_config: &Path) -> Self {
        std::fs::read_to_string(dossier_config.join(FICHIER_PREFERENCES)).map(|t| Self::depuis_texte(&t)).unwrap_or_default()
    }

    pub fn enregistrer(&self, dossier_config: &Path) -> Result<(), String> {
        let fichier = dossier_config.join(FICHIER_PREFERENCES);
        std::fs::create_dir_all(dossier_config).map_err(|e| format!("création de {} : {e}", dossier_config.display()))?;
        std::fs::write(&fichier, self.vers_texte()).map_err(|e| format!("écriture de {} : {e}", fichier.display()))
    }
}

/// Adresse du manifeste : la variable d'environnement si elle est définie, sinon la CI.
pub fn url_manifeste(variable: Option<&str>) -> String {
    variable.map(str::trim).filter(|v| !v.is_empty()).unwrap_or(URL_MANIFESTE).to_string()
}

/// Ce qui s'est passé depuis la dernière image, à signaler à l'utilisateur.
#[derive(Debug, PartialEq, Eq)]
pub enum Evenement {
    /// Une version plus récente est publiée (numéro).
    Disponible(String),
    /// Vérification demandée par l'utilisateur : rien de plus récent.
    ADejour,
    /// Vérification demandée par l'utilisateur : échec (les échecs automatiques restent silencieux).
    Erreur(String),
    InstallationReussie,
    InstallationEchouee(String),
}

struct Installation {
    progression: Arc<Progression>,
    resultat: Receiver<Result<(), String>>,
}

pub struct Controleur {
    pub prefs: Preferences,
    dossier_config: PathBuf,
    url: String,
    cle_publique: Vec<u8>,
    version_courante: String,
    dossier_app: Option<PathBuf>,
    verification: Option<(Receiver<Result<Manifeste, String>>, bool)>,
    /// Version plus récente trouvée (et non ignorée).
    pub disponible: Option<Manifeste>,
    /// Bandeau visible (« Plus tard » le masque jusqu'au prochain démarrage).
    pub banniere: bool,
    pub notes_ouvertes: bool,
    /// Installation sur place possible pour la version disponible (calculé une fois).
    installable: bool,
    installation: Option<Installation>,
}

impl Controleur {
    /// `dossier_app` : dossier de l'exécutable (`None` s'il est introuvable : pas d'installation).
    pub fn nouveau(dossier_config: PathBuf, url: String, dossier_app: Option<PathBuf>) -> Self {
        Self {
            prefs: Preferences::charger(&dossier_config),
            dossier_config,
            url,
            cle_publique: manifeste::decoder_cle(manifeste::CLE_PUBLIQUE).unwrap_or_default(),
            version_courante: crate::version().to_string(),
            dossier_app,
            verification: None,
            disponible: None,
            banniere: false,
            notes_ouvertes: false,
            installable: false,
            installation: None,
        }
    }

    /// Contrôleur de l'application : dossier de l'exécutable en cours, adresse de l'environnement.
    /// Supprime au passage les `.old` d'une mise à jour précédente.
    pub fn standard(dossier_config: PathBuf) -> Self {
        let dossier_app = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
        if let Some(d) = &dossier_app {
            installation::nettoyer_anciens(d);
        }
        Self::nouveau(dossier_config, url_manifeste(std::env::var(VARIABLE_URL).ok().as_deref()), dossier_app)
    }

    /// Lance la vérification de démarrage, sauf si la préférence est coupée ou si `desactive`
    /// (`--sans-mise-a-jour`, `PROJEKT_MISE_A_JOUR=0`). Aucun accès réseau dans ces cas.
    pub fn au_demarrage(&mut self, desactive: bool) {
        if self.prefs.verifier && !desactive {
            self.verifier(false);
        }
    }

    /// Vérifie dans un fil d'arrière-plan. `manuelle` : l'utilisateur attend une réponse, même
    /// « à jour » ou une erreur.
    pub fn verifier(&mut self, manuelle: bool) {
        if self.verification.is_some() || self.installation.is_some() {
            return;
        }
        let (emetteur, recepteur) = mpsc::channel();
        let url = self.url.clone();
        std::thread::spawn(move || {
            let r = reseau::telecharger_texte(&url, manifeste::TAILLE_MAX_MANIFESTE).and_then(|t| manifeste::analyser(&t));
            let _ = emetteur.send(r);
        });
        self.verification = Some((recepteur, manuelle));
    }

    pub fn verification_en_cours(&self) -> bool {
        self.verification.is_some()
    }

    /// À appeler à chaque image : récupère les résultats des fils.
    pub fn sonder(&mut self) -> Vec<Evenement> {
        let mut evenements = vec![];
        if let Some((recepteur, manuelle)) = &self.verification {
            let manuelle = *manuelle;
            match recepteur.try_recv() {
                Ok(r) => {
                    self.verification = None;
                    evenements.extend(self.traiter_manifeste(r, manuelle));
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.verification = None,
            }
        }
        if let Some(i) = &self.installation {
            match i.resultat.try_recv() {
                Ok(Ok(())) => {
                    self.installation = None;
                    evenements.push(Evenement::InstallationReussie);
                }
                Ok(Err(e)) => {
                    self.installation = None;
                    eprintln!("mise à jour : {e}");
                    evenements.push(Evenement::InstallationEchouee(e));
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.installation = None;
                    evenements.push(Evenement::InstallationEchouee("l'installation s'est interrompue".into()));
                }
            }
        }
        evenements
    }

    fn traiter_manifeste(&mut self, r: Result<Manifeste, String>, manuelle: bool) -> Option<Evenement> {
        let manifeste = match r {
            Ok(m) => m,
            Err(e) => {
                // Silencieux au démarrage : le réseau absent n'est pas un problème.
                eprintln!("mise à jour : {e}");
                return manuelle.then_some(Evenement::Erreur(e));
            }
        };
        match manifeste::est_plus_recente(&manifeste.version, &self.version_courante) {
            Ok(true) => {
                if !manuelle && self.prefs.ignoree.as_deref() == Some(manifeste.version.as_str()) {
                    return None;
                }
                let version = manifeste.version.clone();
                self.installable = manifeste.archive().is_some() && self.dossier_app.as_deref().is_some_and(installation::peut_installer);
                self.disponible = Some(manifeste);
                self.banniere = true;
                Some(Evenement::Disponible(version))
            }
            Ok(false) => manuelle.then_some(Evenement::ADejour),
            Err(e) => {
                eprintln!("mise à jour : {e}");
                manuelle.then_some(Evenement::Erreur(e))
            }
        }
    }

    /// « Plus tard » : masque le bandeau jusqu'au prochain démarrage.
    pub fn plus_tard(&mut self) {
        self.banniere = false;
        self.notes_ouvertes = false;
    }

    /// « Ignorer cette version » : mémorisé, le bandeau ne revient pas pour elle.
    pub fn ignorer(&mut self) -> Result<(), String> {
        if let Some(m) = self.disponible.take() {
            self.prefs.ignoree = Some(m.version);
        }
        self.banniere = false;
        self.notes_ouvertes = false;
        self.prefs.enregistrer(&self.dossier_config)
    }

    /// Change la préférence « Vérifier les mises à jour au démarrage » et la mémorise.
    pub fn regler_verification(&mut self, verifier: bool) -> Result<(), String> {
        self.prefs.verifier = verifier;
        self.prefs.enregistrer(&self.dossier_config)
    }

    /// L'installation sur place est-elle possible ? (archive publiée pour cette plateforme,
    /// dossier de l'application inscriptible)
    pub fn installation_possible(&self) -> bool {
        self.disponible.is_some() && self.installable
    }

    pub fn en_installation(&self) -> bool {
        self.installation.is_some()
    }

    pub fn progression(&self) -> Option<&Progression> {
        self.installation.as_ref().map(|i| i.progression.as_ref())
    }

    /// Dossier de l'application (celui de l'exécutable).
    pub fn dossier_app(&self) -> Option<&Path> {
        self.dossier_app.as_deref()
    }

    /// Page à ouvrir quand on ne peut pas installer sur place.
    pub fn page(&self) -> String {
        self.disponible.as_ref().map(|m| m.page.clone()).filter(|p| !p.is_empty()).unwrap_or_else(|| PAGE_PAR_DEFAUT.to_string())
    }

    /// Télécharge, vérifie puis installe la version disponible, dans un fil d'arrière-plan.
    pub fn installer(&mut self) -> Result<(), String> {
        if self.installation.is_some() {
            return Ok(());
        }
        let archive = self.disponible.as_ref().and_then(|m| m.archive()).cloned().ok_or("aucune archive pour cette plateforme")?;
        let dossier = self.dossier_app.clone().ok_or("dossier de l'application introuvable")?;
        let cle = self.cle_publique.clone();
        let progression = Arc::new(Progression::default());
        let (emetteur, resultat) = mpsc::channel();
        let p = progression.clone();
        std::thread::spawn(move || {
            let _ = emetteur.send(installation::installer(&archive, &cle, &dossier, &p));
        });
        self.installation = Some(Installation { progression, resultat });
        Ok(())
    }
}

/// Ouvre une page web dans le navigateur par défaut.
pub fn ouvrir_page(url: &str) -> Result<(), String> {
    reseau::url_autorisee(url)?;
    let mut commande = if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    commande.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    commande.spawn().map(|_| ()).map_err(|e| format!("ouverture de {url} : {e}"))
}

/// Relance demandée : programme et arguments.
static RELANCE: Mutex<Option<(PathBuf, Vec<OsString>)>> = Mutex::new(None);

/// Programme à relancer après l'installation : le lanceur `projekt.sh` s'il existe (Linux, il
/// pointe vers les bibliothèques livrées), sinon l'exécutable. Le chemin de l'exécutable est
/// pris avant l'installation : après, Linux affiche l'ancien fichier comme supprimé.
pub fn programme_de_relance(dossier_app: &Path, exe: &Path) -> PathBuf {
    let lanceur = dossier_app.join("projekt.sh");
    if cfg!(unix) && lanceur.is_file() { lanceur } else { exe.to_path_buf() }
}

/// Programme la relance de l'application avec `projet` une fois la fenêtre fermée.
pub fn demander_relance(programme: PathBuf, projet: Option<PathBuf>) {
    let args = projet.into_iter().map(PathBuf::into_os_string).collect();
    *RELANCE.lock().unwrap_or_else(|e| e.into_inner()) = Some((programme, args));
}

pub fn relance_demandee() -> bool {
    RELANCE.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Lance la nouvelle version si une relance est demandée. À appeler une fois l'interface fermée
/// et détruite : les ports (MCP, Projekt Link) sont alors libres pour le nouveau processus.
pub fn relancer_si_demande() -> Result<(), String> {
    let Some((programme, args)) = RELANCE.lock().unwrap_or_else(|e| e.into_inner()).take() else { return Ok(()) };
    std::process::Command::new(&programme)
        .args(&args)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("relance de {} : {e}", programme.display()))
}

#[cfg(test)]
mod tests {
    use super::manifeste::essais::{archive_signee, cles};
    use super::*;
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    /// Petit serveur HTTP local sur un port éphémère (jamais 47810 ni 47811) : sert des chemins
    /// fixes et compte les connexions reçues.
    struct Serveur {
        base: String,
        connexions: Arc<AtomicUsize>,
        routes: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    }

    impl Serveur {
        fn publier(&self, chemin: &str, corps: Vec<u8>) {
            self.routes.lock().unwrap().insert(chemin.to_string(), corps);
        }
    }

    fn serveur(routes: HashMap<String, Vec<u8>>) -> Serveur {
        let routes = Arc::new(Mutex::new(routes));
        let routes_fil = routes.clone();
        let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = ecoute.local_addr().unwrap().port();
        assert!(port != 47810 && port != 47811);
        let connexions = Arc::new(AtomicUsize::new(0));
        let compteur = connexions.clone();
        std::thread::spawn(move || {
            for flux in ecoute.incoming() {
                let Ok(mut flux) = flux else { continue };
                compteur.fetch_add(1, Ordering::SeqCst);
                let mut requete = vec![0u8; 4096];
                let n = flux.read(&mut requete).unwrap_or(0);
                let texte = String::from_utf8_lossy(&requete[..n]).into_owned();
                let chemin = texte.split_whitespace().nth(1).unwrap_or("/").to_string();
                let trouve = routes_fil.lock().unwrap().get(&chemin).cloned();
                let (statut, corps) = match trouve {
                    Some(c) => ("200 OK", c),
                    None => ("404 Not Found", b"absent".to_vec()),
                };
                let entete = format!("HTTP/1.1 {statut}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", corps.len());
                let _ = flux.write_all(entete.as_bytes());
                let _ = flux.write_all(&corps);
            }
        });
        Serveur { base: format!("http://127.0.0.1:{port}"), connexions, routes }
    }

    fn dossier(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-maj-ctrl-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn controleur(nom: &str, url: String, app: Option<PathBuf>) -> Controleur {
        let mut c = Controleur::nouveau(dossier(nom).join("config"), url, app);
        c.cle_publique = cles().0;
        c
    }

    fn attendre(c: &mut Controleur) -> Vec<Evenement> {
        let debut = Instant::now();
        while debut.elapsed() < Duration::from_secs(15) {
            let e = c.sonder();
            if !e.is_empty() {
                return e;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("aucun événement");
    }

    fn manifeste_json(version: &str, url_archive: &str, archive: &manifeste::Archive) -> String {
        format!(
            r##"{{"version":"{version}","date":"2026-12-01","notes":"# Nouveautés\n- mieux","page":"https://projekt.jibaymcs.fr/nouveautes/",
            "assets":{{"{}":{{"url":"{url_archive}","sha256":"{}","taille":{},"signature":"{}"}}}}}}"##,
            manifeste::plateforme().unwrap_or("windows-x64"),
            archive.sha256,
            archive.taille,
            archive.signature
        )
    }

    fn archive_de_test() -> Vec<u8> {
        use std::io::Cursor;
        let mut sortie = Cursor::new(vec![]);
        let mut z = zip::ZipWriter::new(&mut sortie);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        z.start_file(installation::nom_executable(), options).unwrap();
        z.write_all(b"exe version 9.9.9").unwrap();
        z.finish().unwrap();
        sortie.into_inner()
    }

    #[test]
    fn les_preferences_se_relisent() {
        let p = Preferences { verifier: false, ignoree: Some("0.4.0".into()) };
        assert_eq!(Preferences::depuis_texte(&p.vers_texte()), p);
        assert_eq!(Preferences::depuis_texte(""), Preferences::default());
        assert!(Preferences::default().verifier);
        let d = dossier("prefs");
        p.enregistrer(&d).unwrap();
        assert_eq!(Preferences::charger(&d), p);
    }

    #[test]
    fn l_url_se_surcharge_par_la_variable() {
        assert_eq!(url_manifeste(None), URL_MANIFESTE);
        assert_eq!(url_manifeste(Some("  ")), URL_MANIFESTE);
        assert_eq!(url_manifeste(Some("http://127.0.0.1:1/x.json")), "http://127.0.0.1:1/x.json");
    }

    #[test]
    fn aucun_acces_reseau_si_la_preference_est_coupee_ou_l_option_passee() {
        let s = serveur(HashMap::new());
        let url = format!("{}/latest.json", s.base);

        let mut c = controleur("coupee", url.clone(), None);
        c.prefs.verifier = false;
        c.au_demarrage(false);
        assert!(!c.verification_en_cours());

        let mut c = controleur("option", url.clone(), None);
        c.au_demarrage(true);
        assert!(!c.verification_en_cours());

        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(s.connexions.load(Ordering::SeqCst), 0);

        // Préférence active : une seule requête, en arrière-plan.
        let mut c = controleur("active", url, None);
        c.au_demarrage(false);
        assert!(c.verification_en_cours());
        let _ = attendre_ou_rien(&mut c);
        assert_eq!(s.connexions.load(Ordering::SeqCst), 1);
    }

    /// Attend la fin d'une vérification automatique (qui peut ne rien signaler).
    fn attendre_ou_rien(c: &mut Controleur) -> Vec<Evenement> {
        let debut = Instant::now();
        let mut tous = vec![];
        while c.verification_en_cours() && debut.elapsed() < Duration::from_secs(15) {
            tous.extend(c.sonder());
            std::thread::sleep(Duration::from_millis(10));
        }
        tous
    }

    #[test]
    fn une_version_plus_recente_est_signalee_puis_installee_depuis_un_serveur_local() {
        if manifeste::plateforme().is_none() {
            return;
        }
        let octets = archive_de_test();
        let archive = archive_signee(&octets, "");
        let s = serveur(HashMap::new());
        s.publier("/Projekt-9.9.9.zip", octets);
        s.publier("/latest.json", manifeste_json("9.9.9", &format!("{}/Projekt-9.9.9.zip", s.base), &archive).into_bytes());
        let m = &s;

        let app = dossier("installation").join("Projekt");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join(installation::nom_executable()), "exe ancien").unwrap();
        let mut c = controleur("serveur", format!("{}/latest.json", m.base), Some(app.clone()));

        c.verifier(true);
        assert_eq!(attendre(&mut c), [Evenement::Disponible("9.9.9".into())]);
        assert!(c.banniere);
        assert!(c.disponible.as_ref().unwrap().notes.contains("mieux"));
        assert!(c.installation_possible());

        c.installer().unwrap();
        assert_eq!(attendre(&mut c), [Evenement::InstallationReussie]);
        assert_eq!(std::fs::read_to_string(app.join(installation::nom_executable())).unwrap(), "exe version 9.9.9");
        assert!(!c.en_installation());
    }

    #[test]
    fn une_archive_mal_signee_servie_par_le_reseau_est_refusee_sans_rien_ecrire() {
        if manifeste::plateforme().is_none() {
            return;
        }
        let octets = archive_de_test();
        let mut archive = archive_signee(&octets, "");
        archive.signature = archive_signee(b"autre", "").signature;
        let s = serveur(HashMap::new());
        s.publier("/a.zip", octets);
        s.publier("/latest.json", manifeste_json("9.9.9", &format!("{}/a.zip", s.base), &archive).into_bytes());
        let m = &s;

        let app = dossier("refus-reseau").join("Projekt");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join(installation::nom_executable()), "exe ancien").unwrap();
        let mut c = controleur("refus", format!("{}/latest.json", m.base), Some(app.clone()));
        c.verifier(true);
        attendre(&mut c);
        c.installer().unwrap();
        let e = attendre(&mut c);
        assert!(matches!(&e[..], [Evenement::InstallationEchouee(m)] if m.contains("signature")), "{e:?}");
        assert_eq!(std::fs::read_to_string(app.join(installation::nom_executable())).unwrap(), "exe ancien");
        assert_eq!(std::fs::read_dir(&app).unwrap().count(), 1);
    }

    #[test]
    fn a_jour_erreur_et_version_ignoree() {
        let mut routes = HashMap::new();
        routes.insert("/egale.json".to_string(), format!(r#"{{"version":"{}"}}"#, crate::version()).into_bytes());
        routes.insert("/neuve.json".to_string(), br#"{"version":"99.0.0"}"#.to_vec());
        routes.insert("/casse.json".to_string(), b"pas du json".to_vec());
        let s = serveur(routes);

        let mut c = controleur("egale", format!("{}/egale.json", s.base), None);
        c.verifier(true);
        assert_eq!(attendre(&mut c), [Evenement::ADejour]);
        assert!(c.disponible.is_none());

        let mut c = controleur("casse", format!("{}/casse.json", s.base), None);
        c.verifier(true);
        assert!(matches!(&attendre(&mut c)[..], [Evenement::Erreur(_)]));
        // Une erreur automatique reste silencieuse.
        c.verifier(false);
        assert!(attendre_ou_rien(&mut c).is_empty());
        let mut c = controleur("introuvable", format!("{}/absent.json", s.base), None);
        c.verifier(false);
        assert!(attendre_ou_rien(&mut c).is_empty());

        // Version ignorée : plus de bandeau au démarrage, mais une recherche manuelle la montre.
        let mut c = controleur("ignoree", format!("{}/neuve.json", s.base), None);
        c.verifier(false);
        assert_eq!(attendre(&mut c), [Evenement::Disponible("99.0.0".into())]);
        c.ignorer().unwrap();
        assert!(!c.banniere && c.disponible.is_none());
        assert_eq!(Preferences::charger(&c.dossier_config).ignoree.as_deref(), Some("99.0.0"));
        c.verifier(false);
        assert!(attendre_ou_rien(&mut c).is_empty());
        assert!(c.disponible.is_none());
        c.verifier(true);
        assert_eq!(attendre(&mut c), [Evenement::Disponible("99.0.0".into())]);
        c.plus_tard();
        assert!(!c.banniere);
    }

    #[test]
    fn la_relance_choisit_le_lanceur_s_il_existe() {
        let app = dossier("relance");
        let exe = app.join("projekt");
        assert_eq!(programme_de_relance(&app, &exe), exe);
        std::fs::write(app.join("projekt.sh"), "#!/bin/sh\n").unwrap();
        if cfg!(unix) {
            assert_eq!(programme_de_relance(&app, &exe), app.join("projekt.sh"));
        }
    }
}
