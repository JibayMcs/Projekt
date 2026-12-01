//! `output.screen` : relaie la texture de son entrée, sans copie.

use crate::{Contexte, Operateur, Resultat, operateur};

#[derive(Default)]
struct SortieEcran;

impl Operateur for SortieEcran {
    fn evaluer(&mut self, _ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        Ok(Resultat::Relais("input".into()))
    }
}

operateur!("output.screen", SortieEcran);
