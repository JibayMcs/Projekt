//! `channels.constant` : plusieurs canaux nommés à valeur fixe. Le paramètre `canaux` suit la
//! forme `nom = valeur`, séparés par `;` (ou un retour à la ligne).

use crate::{Contexte, Operateur, Resultat, operateur};

#[derive(Default)]
struct Constante;

/// Lit `nom = valeur; nom2 = valeur2`. Une ligne mal formée est une erreur portée par le nœud.
fn parser_canaux(texte: &str) -> Result<Vec<(String, f32)>, String> {
    let mut canaux = Vec::new();
    for morceau in texte.split([';', '\n']).map(str::trim).filter(|m| !m.is_empty()) {
        let (nom, valeur) = morceau.split_once('=').ok_or_else(|| format!("canal sans « = » : « {morceau} »"))?;
        let nom = nom.trim();
        if nom.is_empty() {
            return Err(format!("canal sans nom : « {morceau} »"));
        }
        let valeur: f32 = valeur.trim().parse().map_err(|_| format!("valeur illisible : « {morceau} »"))?;
        if !valeur.is_finite() {
            return Err(format!("valeur non finie : « {morceau} »"));
        }
        canaux.push((nom.to_string(), valeur));
    }
    Ok(canaux)
}

impl Operateur for Constante {
    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        parser_canaux(&ctx.params.texte("channels")).map(Resultat::Canaux)
    }
}

operateur!("channels.constant", Constante);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn plusieurs_canaux_nommes() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = ajouter(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 0.5; y = -2 ;\nz=3".into()));
        e.evaluate(g.graph(), 0.0, &[c]).unwrap();
        assert_eq!(e.canaux(c), [("x".to_string(), 0.5), ("y".to_string(), -2.0), ("z".to_string(), 3.0)]);
        assert!(e.erreur(c).is_none());
    }

    #[test]
    fn ligne_invalide_signalee() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = ajouter(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 1; y".into()));
        e.evaluate(g.graph(), 0.0, &[c]).unwrap();
        assert!(e.erreur(c).unwrap().contains("« = »"));
    }
}
