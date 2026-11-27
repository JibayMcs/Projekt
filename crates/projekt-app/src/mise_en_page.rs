//! Mise en page de l'interface mémorisée entre deux séances : largeur des panneaux, panneau
//! de gauche affiché. Fichier texte `interface.txt` de la configuration (`clé=valeur`, une par ligne).

/// Panneau affiché à gauche.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Gauche {
    #[default]
    Bibliotheque,
    Arborescence,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MiseEnPage {
    pub gauche: f32,
    pub droite: f32,
    pub gauche_ouvert: bool,
    pub onglet_gauche: Gauche,
}

impl Default for MiseEnPage {
    fn default() -> Self {
        Self {
            gauche: 250.0,
            droite: 340.0,
            gauche_ouvert: true,
            onglet_gauche: Gauche::Bibliotheque,
        }
    }
}

/// Bornes des largeurs : un fichier abîmé ne doit pas rendre l'interface inutilisable.
pub const LARGEUR_MIN: f32 = 160.0;
pub const LARGEUR_MAX: f32 = 700.0;

impl MiseEnPage {
    pub fn depuis_texte(texte: &str) -> Self {
        let mut m = Self::default();
        for ligne in texte.lines() {
            let Some((cle, valeur)) = ligne.split_once('=') else {
                continue;
            };
            let (cle, valeur) = (cle.trim(), valeur.trim());
            let largeur = || {
                valeur
                    .parse::<f32>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .map(|v| v.clamp(LARGEUR_MIN, LARGEUR_MAX))
            };
            match cle {
                "gauche" => m.gauche = largeur().unwrap_or(m.gauche),
                "droite" => m.droite = largeur().unwrap_or(m.droite),
                "gauche_ouvert" => m.gauche_ouvert = valeur != "0",
                "onglet_gauche" => {
                    m.onglet_gauche = if valeur == "arborescence" {
                        Gauche::Arborescence
                    } else {
                        Gauche::Bibliotheque
                    };
                }
                _ => {}
            }
        }
        m
    }

    pub fn vers_texte(&self) -> String {
        format!(
            "gauche={:.0}\ndroite={:.0}\ngauche_ouvert={}\nonglet_gauche={}\n",
            self.gauche,
            self.droite,
            u8::from(self.gauche_ouvert),
            if self.onglet_gauche == Gauche::Arborescence {
                "arborescence"
            } else {
                "bibliotheque"
            }
        )
    }

    /// Deux mises en page qui ne diffèrent que d'un pixel sont les mêmes (évite d'écrire le
    /// fichier à chaque image pendant qu'on tire sur un séparateur).
    pub fn equivalente(&self, autre: &Self) -> bool {
        (self.gauche - autre.gauche).abs() < 1.0
            && (self.droite - autre.droite).abs() < 1.0
            && self.gauche_ouvert == autre.gauche_ouvert
            && self.onglet_gauche == autre.onglet_gauche
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_mise_en_page_fait_l_aller_retour() {
        let m = MiseEnPage {
            gauche: 301.0,
            droite: 412.0,
            gauche_ouvert: false,
            onglet_gauche: Gauche::Arborescence,
        };
        assert_eq!(MiseEnPage::depuis_texte(&m.vers_texte()), m);
    }

    #[test]
    fn un_fichier_abime_donne_des_valeurs_raisonnables() {
        let m = MiseEnPage::depuis_texte(
            "gauche=-4\ndroite=abc\nn'importe quoi\ngauche_ouvert=1\nonglet_gauche=zzz",
        );
        assert_eq!(m.gauche, LARGEUR_MIN);
        assert_eq!(m.droite, MiseEnPage::default().droite);
        assert!(m.gauche_ouvert);
        assert_eq!(m.onglet_gauche, Gauche::Bibliotheque);
        assert_eq!(MiseEnPage::depuis_texte(""), MiseEnPage::default());
    }

    #[test]
    fn un_ecart_d_un_pixel_n_est_pas_un_changement() {
        let a = MiseEnPage::default();
        let b = MiseEnPage {
            gauche: a.gauche + 0.4,
            ..a
        };
        assert!(a.equivalente(&b));
        assert!(!a.equivalente(&MiseEnPage {
            droite: a.droite + 3.0,
            ..a
        }));
    }
}
