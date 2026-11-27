//! Détection (au mieux) des écrans pour le menu Sortie.
//!
//! egui ne liste pas les moniteurs : sous Linux on lit `xrandr --listmonitors` (l'ordre est
//! celui de winit, qui interroge la même source), ailleurs on propose l'écran principal.
//! L'indice sert à `ViewportCommand::SetMonitor`.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ecran {
    pub nom: String,
    pub largeur: u32,
    pub hauteur: u32,
}

impl Ecran {
    pub fn libelle(&self) -> String {
        if self.largeur > 0 { format!("{} ({}x{})", self.nom, self.largeur, self.hauteur) } else { self.nom.clone() }
    }
}

pub fn detecter() -> Vec<Ecran> {
    #[cfg(target_os = "linux")]
    if let Ok(sortie) = std::process::Command::new("xrandr").arg("--listmonitors").output()
        && sortie.status.success()
    {
        let liste = analyser_xrandr(&String::from_utf8_lossy(&sortie.stdout));
        if !liste.is_empty() {
            return liste;
        }
    }
    vec![Ecran { nom: "Écran principal".into(), largeur: 0, hauteur: 0 }]
}

/// Lignes du type ` 0: +*HDMI-1 1920/527x1080/296+0+0  HDMI-1`.
pub(crate) fn analyser_xrandr(texte: &str) -> Vec<Ecran> {
    texte
        .lines()
        .filter_map(|l| {
            let (_, reste) = l.split_once(':')?;
            let mut mots = reste.split_whitespace();
            mots.next()?; // +*NOM
            let geometrie = mots.next()?;
            let nom = mots.next().map(str::to_string).unwrap_or_default();
            let (l_, h_) = geometrie.split_once('x')?;
            let largeur = l_.split('/').next()?.parse().ok()?;
            let hauteur = h_.split('/').next()?.parse().ok()?;
            Some(Ecran { nom, largeur, hauteur })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xrandr_est_analyse() {
        let t = "Monitors: 2\n 0: +*DP-1 2560/597x1440/336+0+0  DP-1\n 1: +HDMI-1 1920/527x1080/296+2560+0  HDMI-1\n";
        let e = analyser_xrandr(t);
        assert_eq!(e.len(), 2);
        assert_eq!(e[1], Ecran { nom: "HDMI-1".into(), largeur: 1920, hauteur: 1080 });
    }
}
