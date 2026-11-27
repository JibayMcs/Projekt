//! `texture.couleur` : la texture de sortie est effacée avec la couleur choisie.

use crate::{Contexte, Operateur, Resultat, operateur};

#[derive(Default)]
struct Couleur;

impl Operateur for Couleur {
    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let sortie = ctx.texture_sortie()?;
        let c = ctx.params.couleur("couleur");
        ctx.effacer(&sortie.vue, c);
        Ok(Resultat::Image)
    }
}

operateur!("texture.couleur", Couleur);
