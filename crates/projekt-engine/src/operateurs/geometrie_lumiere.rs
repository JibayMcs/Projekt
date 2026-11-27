//! `geometrie.lumiere` : une lumière (ambiante, directionnelle, ponctuelle) portée par une
//! géométrie vide, à relier à une entrée `lumiere` du nœud Rendu 3D.

use std::rc::Rc;

use crate::materiau::{GenreLumiere, Lumiere};
use crate::{Contexte, Geometrie, Operateur, Resultat, operateur};

#[derive(Default)]
struct NoeudLumiere;

impl Operateur for NoeudLumiere {
    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let p = ctx.params;
        let c = p.couleur("couleur");
        let k = p.float("intensite").max(0.0);
        let d = p.vec3("direction");
        let long = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let direction = if long > 1e-9 { [d[0] / long, d[1] / long, d[2] / long] } else { [0.0, -1.0, 0.0] };
        let lumiere = Lumiere {
            genre: match p.entier("genre") {
                0 => GenreLumiere::Ambiante,
                2 => GenreLumiere::Ponctuelle,
                _ => GenreLumiere::Directionnelle,
            },
            couleur: [c[0] * k, c[1] * k, c[2] * k],
            direction,
            position: p.vec3("position"),
            portee: p.float("portee").max(1e-3),
        };
        Ok(Resultat::Geometrie(Rc::new(Geometrie::depuis_lumiere(lumiere))))
    }
}

operateur!("geometrie.lumiere", NoeudLumiere);
