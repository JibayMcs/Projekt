//! Installation d'une version : téléchargement en mémoire, vérification (taille, SHA-256,
//! signature), extraction dans un dossier temporaire voisin, puis remplacement des fichiers de
//! l'application avec retour arrière en cas d'échec.
//!
//! Rien n'est écrit dans le dossier de l'application avant que l'archive soit vérifiée.

use std::fs;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};

use super::manifeste::{Archive, verifier_archive};
use super::reseau::{Etape, Progression, telecharger_octets};

/// Suffixe des fichiers remplacés, supprimés dès que possible (au démarrage suivant sous Windows,
/// où un exécutable en cours ne s'efface pas).
pub const SUFFIXE_ANCIEN: &str = ".old";
/// Liste des `.old` qui n'ont pas pu être supprimés, relue au démarrage suivant.
const FICHIER_RESTES: &str = ".projekt-maj-restes.txt";

/// Nom de l'exécutable dans le dossier de l'application.
pub fn nom_executable() -> &'static str {
    if cfg!(windows) { "projekt.exe" } else { "projekt" }
}

/// Vrai pour un binaire de développement (`target/debug`, `target/release`) : jamais remplacé.
pub fn est_build_de_dev(dossier_app: &Path) -> bool {
    dossier_app.join(".fingerprint").exists() || dossier_app.join("deps").is_dir()
}

/// Dossier temporaire voisin du dossier de l'application (même volume, remplacement rapide),
/// ou à défaut un dossier caché à l'intérieur. `None` : le dossier n'est pas inscriptible.
fn creer_dossier_temporaire(dossier_app: &Path) -> Option<PathBuf> {
    let nom = dossier_app.file_name()?.to_string_lossy().into_owned();
    let mut candidats = vec![];
    if let Some(parent) = dossier_app.parent() {
        candidats.push(parent.join(format!(".{nom}-maj-{}", std::process::id())));
    }
    candidats.push(dossier_app.join(format!(".maj-{}", std::process::id())));
    candidats.into_iter().find(|c| {
        let _ = fs::remove_dir_all(c);
        fs::create_dir(c).is_ok()
    })
}

/// Le dossier de l'application peut-il être mis à jour sur place ? Sinon (installation
/// système, dossier en lecture seule, build de développement), on ouvre la page de téléchargement.
pub fn peut_installer(dossier_app: &Path) -> bool {
    if est_build_de_dev(dossier_app) {
        return false;
    }
    // Les fichiers à remplacer doivent être modifiables : on teste l'exécutable lui-même.
    let exe = dossier_app.join(nom_executable());
    if !exe.is_file() || fs::metadata(&exe).is_ok_and(|m| m.permissions().readonly()) {
        return false;
    }
    match creer_dossier_temporaire(dossier_app) {
        Some(d) => {
            let _ = fs::remove_dir_all(d);
            true
        }
        None => false,
    }
}

/// Supprime le dossier temporaire à la fin, réussite ou non.
struct Nettoyage(PathBuf);

impl Drop for Nettoyage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Télécharge, vérifie et installe `archive` dans `dossier_app`.
pub fn installer(archive: &Archive, cle_publique: &[u8], dossier_app: &Path, progression: &Progression) -> Result<(), String> {
    progression.passer_a(Etape::Preparation);
    let temporaire = creer_dossier_temporaire(dossier_app).ok_or("dossier de l'application non inscriptible")?;
    let _nettoyage = Nettoyage(temporaire.clone());

    progression.passer_a(Etape::Telechargement);
    let octets = telecharger_octets(&archive.url, archive.taille, progression)?;
    installer_depuis_octets(&octets, archive, cle_publique, dossier_app, &temporaire, progression)
}

/// Suite de [`installer`] pour une archive déjà reçue : vérifie, extrait dans `temporaire`,
/// remplace les fichiers de `dossier_app`.
pub fn installer_depuis_octets(
    octets: &[u8],
    archive: &Archive,
    cle_publique: &[u8],
    dossier_app: &Path,
    temporaire: &Path,
    progression: &Progression,
) -> Result<(), String> {
    progression.passer_a(Etape::Verification);
    verifier_archive(octets, archive, cle_publique)?;

    progression.passer_a(Etape::Extraction);
    let contenu = temporaire.join("contenu");
    fs::create_dir_all(&contenu).map_err(|e| format!("création de {} : {e}", contenu.display()))?;
    extraire(octets, &contenu)?;
    let racine = racine_du_contenu(&contenu)?;

    progression.passer_a(Etape::Remplacement);
    remplacer_fichiers(&racine, dossier_app)?;
    progression.passer_a(Etape::Termine);
    Ok(())
}

/// Extrait une archive zip ou tar.gz (reconnue à ses premiers octets) dans `dossier`.
pub fn extraire(octets: &[u8], dossier: &Path) -> Result<(), String> {
    if octets.starts_with(b"PK\x03\x04") {
        extraire_zip(octets, dossier)
    } else if octets.starts_with(&[0x1f, 0x8b]) {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(octets));
        tar.set_preserve_permissions(true);
        tar.unpack(dossier).map_err(|e| format!("extraction de l'archive tar.gz : {e}"))
    } else {
        Err("format d'archive inconnu (zip ou tar.gz attendu)".into())
    }
}

fn extraire_zip(octets: &[u8], dossier: &Path) -> Result<(), String> {
    let erreur = |e: &dyn std::fmt::Display| format!("extraction de l'archive zip : {e}");
    let mut zip = zip::ZipArchive::new(Cursor::new(octets)).map_err(|e| erreur(&e))?;
    for i in 0..zip.len() {
        let mut entree = zip.by_index(i).map_err(|e| erreur(&e))?;
        let relatif = entree.enclosed_name().ok_or_else(|| format!("chemin dangereux dans l'archive : {}", entree.name()))?;
        let cible = dossier.join(relatif);
        if entree.is_dir() {
            fs::create_dir_all(&cible).map_err(|e| erreur(&e))?;
            continue;
        }
        if let Some(parent) = cible.parent() {
            fs::create_dir_all(parent).map_err(|e| erreur(&e))?;
        }
        let mut sortie = fs::File::create(&cible).map_err(|e| erreur(&e))?;
        io::copy(&mut entree, &mut sortie).map_err(|e| erreur(&e))?;
        #[cfg(unix)]
        if let Some(mode) = entree.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&cible, fs::Permissions::from_mode(mode & 0o777));
        }
    }
    Ok(())
}

/// Dossier qui contient l'exécutable : la racine extraite, ou son unique sous-dossier.
fn racine_du_contenu(extrait: &Path) -> Result<PathBuf, String> {
    if extrait.join(nom_executable()).is_file() {
        return Ok(extrait.to_path_buf());
    }
    let sous_dossiers: Vec<PathBuf> = fs::read_dir(extrait)
        .map_err(|e| format!("lecture de {} : {e}", extrait.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    sous_dossiers
        .into_iter()
        .find(|d| d.join(nom_executable()).is_file())
        .ok_or_else(|| format!("l'archive ne contient pas {}", nom_executable()))
}

/// Un fichier posé : où, et l'ancien contenu mis de côté (pour revenir en arrière).
struct Pose {
    cible: PathBuf,
    ancien: Option<PathBuf>,
}

fn avec_suffixe(chemin: &Path, suffixe: &str) -> PathBuf {
    let mut nom = chemin.file_name().unwrap_or_default().to_os_string();
    nom.push(suffixe);
    chemin.with_file_name(nom)
}

/// Remplace les fichiers de `cible` par ceux de `source` (même arborescence). Chaque fichier est
/// d'abord copié à côté (`.nouveau`), l'ancien est renommé en `.old` (permis sous Windows même
/// pour l'exécutable en cours), puis le nouveau prend sa place. Un échec rétablit tout.
/// Les fichiers de `cible` absents de `source` ne sont pas touchés.
pub fn remplacer_fichiers(source: &Path, cible: &Path) -> Result<(), String> {
    let mut poses = vec![];
    if let Err(e) = copier_dossier(source, cible, &mut poses) {
        retour_arriere(&poses);
        return Err(format!("{e} (ancienne version rétablie)"));
    }
    let restes: Vec<PathBuf> = poses
        .iter()
        .filter_map(|p| p.ancien.as_ref())
        .filter(|ancien| fs::remove_file(ancien).is_err())
        .cloned()
        .collect();
    if !restes.is_empty() {
        noter_restes(cible, &restes);
    }
    Ok(())
}

fn copier_dossier(source: &Path, cible: &Path, poses: &mut Vec<Pose>) -> Result<(), String> {
    fs::create_dir_all(cible).map_err(|e| format!("création de {} : {e}", cible.display()))?;
    let entrees = fs::read_dir(source).map_err(|e| format!("lecture de {} : {e}", source.display()))?;
    for entree in entrees {
        let entree = entree.map_err(|e| e.to_string())?;
        let src = entree.path();
        let dest = cible.join(entree.file_name());
        let type_ = entree.file_type().map_err(|e| e.to_string())?;
        if type_.is_dir() {
            copier_dossier(&src, &dest, poses)?;
        } else {
            poser_fichier(&src, &dest, type_.is_symlink(), poses)?;
        }
    }
    Ok(())
}

fn poser_fichier(src: &Path, dest: &Path, lien: bool, poses: &mut Vec<Pose>) -> Result<(), String> {
    let nouveau = avec_suffixe(dest, ".nouveau");
    let _ = fs::remove_file(&nouveau);
    let echec = |quoi: &str, e: io::Error| format!("{quoi} {} : {e}", dest.display());
    if lien {
        copier_lien(src, &nouveau).map_err(|e| echec("création du lien", e))?;
    } else {
        fs::copy(src, &nouveau).map_err(|e| echec("copie vers", e))?;
        #[cfg(unix)]
        if dest.file_name().is_some_and(|n| n == nom_executable() || n.to_string_lossy().ends_with(".sh")) {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&nouveau, fs::Permissions::from_mode(0o755));
        }
    }
    let ancien = if dest.symlink_metadata().is_ok() {
        let ancien = avec_suffixe(dest, SUFFIXE_ANCIEN);
        let _ = fs::remove_file(&ancien);
        if let Err(e) = fs::rename(dest, &ancien) {
            let _ = fs::remove_file(&nouveau);
            return Err(echec("remplacement de", e));
        }
        Some(ancien)
    } else {
        None
    };
    if let Err(e) = fs::rename(&nouveau, dest) {
        if let Some(a) = &ancien {
            let _ = fs::rename(a, dest);
        }
        let _ = fs::remove_file(&nouveau);
        return Err(echec("pose de", e));
    }
    poses.push(Pose { cible: dest.to_path_buf(), ancien });
    Ok(())
}

#[cfg(unix)]
fn copier_lien(src: &Path, dest: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(src)?, dest)
}

#[cfg(not(unix))]
fn copier_lien(src: &Path, dest: &Path) -> io::Result<()> {
    fs::copy(src, dest).map(|_| ())
}

fn retour_arriere(poses: &[Pose]) {
    for p in poses.iter().rev() {
        let _ = fs::remove_file(&p.cible);
        if let Some(a) = &p.ancien {
            let _ = fs::rename(a, &p.cible);
        }
    }
}

fn noter_restes(dossier_app: &Path, restes: &[PathBuf]) {
    let fichier = dossier_app.join(FICHIER_RESTES);
    let mut texte = fs::read_to_string(&fichier).unwrap_or_default();
    for r in restes {
        if let Ok(relatif) = r.strip_prefix(dossier_app) {
            texte.push_str(&relatif.to_string_lossy());
            texte.push('\n');
        }
    }
    let _ = fs::write(fichier, texte);
}

/// Supprime les `.old` laissés par une mise à jour précédente (au démarrage). Renvoie le nombre
/// de fichiers supprimés. Seuls les fichiers notés par l'installation sont touchés.
pub fn nettoyer_anciens(dossier_app: &Path) -> usize {
    let fichier = dossier_app.join(FICHIER_RESTES);
    let Ok(texte) = fs::read_to_string(&fichier) else { return 0 };
    let (mut supprimes, mut restants) = (0, String::new());
    for ligne in texte.lines().filter(|l| !l.is_empty()) {
        // Seuls les `.old` relatifs au dossier de l'application sont acceptés.
        if !ligne.ends_with(SUFFIXE_ANCIEN) || ligne.contains("..") || Path::new(ligne).is_absolute() {
            continue;
        }
        let chemin = dossier_app.join(ligne);
        if !chemin.exists() {
            continue;
        }
        if fs::remove_file(&chemin).is_ok() {
            supprimes += 1;
        } else {
            restants.push_str(ligne);
            restants.push('\n');
        }
    }
    if restants.is_empty() {
        let _ = fs::remove_file(&fichier);
    } else {
        let _ = fs::write(&fichier, restants);
    }
    supprimes
}

#[cfg(test)]
mod tests {
    use super::super::manifeste::essais::{archive_signee, cles};
    use super::*;

    fn dossier(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-maj-test-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Zip d'une version : un dossier racine, l'exécutable, une bibliothèque et un fichier de données.
    fn zip_version(marque: &str) -> Vec<u8> {
        use std::io::Write;
        let mut sortie = Cursor::new(vec![]);
        let mut z = zip::ZipWriter::new(&mut sortie);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (nom, contenu) in [
            (format!("Projekt/{}", nom_executable()), format!("exe {marque}")),
            ("Projekt/lib/libx.so".to_string(), format!("lib {marque}")),
            ("Projekt/nouveau.txt".to_string(), format!("neuf {marque}")),
        ] {
            z.start_file(nom, options).unwrap();
            z.write_all(contenu.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        sortie.into_inner()
    }

    fn tar_gz_version(marque: &str) -> Vec<u8> {
        let mut constructeur = tar::Builder::new(flate2::write::GzEncoder::new(vec![], flate2::Compression::fast()));
        for (nom, contenu) in [(nom_executable(), format!("exe {marque}")), ("lib/libx.so", format!("lib {marque}"))] {
            let mut en_tete = tar::Header::new_gnu();
            en_tete.set_size(contenu.len() as u64);
            en_tete.set_mode(0o644);
            en_tete.set_cksum();
            constructeur.append_data(&mut en_tete, nom, contenu.as_bytes()).unwrap();
        }
        constructeur.into_inner().unwrap().finish().unwrap()
    }

    /// Dossier d'application existant : ancien exécutable, ancienne bibliothèque, fichier à soi.
    fn application(nom: &str) -> PathBuf {
        let app = dossier(nom).join("Projekt");
        fs::create_dir_all(app.join("lib")).unwrap();
        fs::write(app.join(nom_executable()), "exe ancien").unwrap();
        fs::write(app.join("lib/libx.so"), "lib ancien").unwrap();
        fs::write(app.join("perso.txt"), "a moi").unwrap();
        app
    }

    fn contenu(chemin: PathBuf) -> String {
        fs::read_to_string(chemin).unwrap()
    }

    fn lister(d: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    #[test]
    fn une_mise_a_jour_zip_remplace_les_fichiers() {
        let app = application("zip");
        let (cle, _) = cles();
        let octets = zip_version("v2");
        let archive = archive_signee(&octets, "http://x/a.zip");
        let temp = dossier("zip-temp");
        installer_depuis_octets(&octets, &archive, &cle, &app, &temp, &Progression::default()).unwrap();
        assert_eq!(contenu(app.join(nom_executable())), "exe v2");
        assert_eq!(contenu(app.join("lib/libx.so")), "lib v2");
        assert_eq!(contenu(app.join("nouveau.txt")), "neuf v2");
        assert_eq!(contenu(app.join("perso.txt")), "a moi");
        // Aucun reste : ni `.old` ni `.nouveau`.
        assert_eq!(lister(&app), ["lib", "nouveau.txt", "perso.txt", nom_executable()].map(String::from));
        assert_eq!(lister(&app.join("lib")), ["libx.so"]);
    }

    #[test]
    fn une_mise_a_jour_tar_gz_remplace_les_fichiers() {
        let app = application("targz");
        let (cle, _) = cles();
        let octets = tar_gz_version("v3");
        let archive = archive_signee(&octets, "http://x/a.tar.gz");
        let temp = dossier("targz-temp");
        installer_depuis_octets(&octets, &archive, &cle, &app, &temp, &Progression::default()).unwrap();
        assert_eq!(contenu(app.join(nom_executable())), "exe v3");
        assert_eq!(contenu(app.join("lib/libx.so")), "lib v3");
        assert_eq!(contenu(app.join("perso.txt")), "a moi");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(app.join(nom_executable())).unwrap().permissions().mode();
            assert_eq!(mode & 0o111, 0o111, "l'exécutable reste exécutable");
        }
    }

    #[test]
    fn une_archive_invalide_est_refusee_sans_rien_ecrire() {
        let app = application("refus");
        let avant = lister(&app);
        let (cle, _) = cles();
        let octets = zip_version("v2");
        let temp = dossier("refus-temp");

        let mut mauvais_sha = archive_signee(&octets, "http://x/a.zip");
        mauvais_sha.sha256 = "00".repeat(32);
        let mut mauvaise_signature = archive_signee(&octets, "http://x/a.zip");
        mauvaise_signature.signature = archive_signee(b"autre", "").signature;
        for archive in [mauvais_sha, mauvaise_signature] {
            let e = installer_depuis_octets(&octets, &archive, &cle, &app, &temp, &Progression::default()).unwrap_err();
            assert!(e.contains("SHA-256") || e.contains("signature"), "{e}");
            assert_eq!(lister(&app), avant);
            assert_eq!(contenu(app.join(nom_executable())), "exe ancien");
            // Rien non plus dans le dossier temporaire : l'extraction n'a pas commencé.
            assert!(lister(&temp).is_empty());
        }
    }

    #[test]
    fn un_echec_en_cours_de_remplacement_retablit_l_ancienne_version() {
        let app = application("retour");
        let source = dossier("retour-source");
        fs::write(source.join(nom_executable()), "exe neuf").unwrap();
        // `sous` est un dossier dans la source mais un fichier dans l'application : la pose échoue.
        fs::create_dir(source.join("sous")).unwrap();
        fs::write(source.join("sous/f.txt"), "x").unwrap();
        fs::write(app.join("sous"), "fichier").unwrap();
        let e = remplacer_fichiers(&source, &app).unwrap_err();
        assert!(e.contains("rétablie"), "{e}");
        assert_eq!(contenu(app.join(nom_executable())), "exe ancien");
        assert_eq!(contenu(app.join("lib/libx.so")), "lib ancien");
        assert_eq!(contenu(app.join("perso.txt")), "a moi");
        assert_eq!(contenu(app.join("sous")), "fichier");
        assert_eq!(lister(&app), ["lib", "perso.txt", nom_executable(), "sous"].map(String::from));
    }

    #[test]
    fn les_formats_inconnus_et_les_chemins_dangereux_sont_refuses() {
        let d = dossier("extraction");
        assert!(extraire(b"n'importe quoi", &d).unwrap_err().contains("format"));
        assert!(extraire(b"PK\x03\x04tronque", &d).is_err());
        // L'archive sans exécutable est refusée avant tout remplacement.
        let sans_exe = dossier("sans-exe");
        fs::write(sans_exe.join("lisez-moi.txt"), "x").unwrap();
        assert!(racine_du_contenu(&sans_exe).is_err());
    }

    #[test]
    fn les_anciens_fichiers_notes_sont_nettoyes_au_demarrage() {
        let app = application("nettoyage");
        fs::write(app.join("projekt.old"), "x").unwrap();
        fs::write(app.join("utilisateur.old"), "à moi, pas noté").unwrap();
        noter_restes(&app, &[app.join("projekt.old")]);
        assert_eq!(nettoyer_anciens(&app), 1);
        assert!(!app.join("projekt.old").exists());
        assert!(app.join("utilisateur.old").exists(), "un .old non noté n'est pas touché");
        assert!(!app.join(FICHIER_RESTES).exists());
        assert_eq!(nettoyer_anciens(&app), 0);
    }

    #[test]
    fn un_build_de_developpement_n_est_jamais_remplace() {
        let app = application("dev");
        assert!(peut_installer(&app));
        fs::create_dir(app.join("deps")).unwrap();
        assert!(!peut_installer(&app));
        assert!(!peut_installer(&app.join("inexistant")));
    }
}
