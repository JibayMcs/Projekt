//! `canaux.camera3d` : canaux `azimut` (animé par la rotation automatique), `elevation`,
//! `distance`, `champ`, `cible_x`, `cible_y`, `cible_z`. Reliée à l'entrée `camera` d'un nœud 3D,
//! elle pilote sa caméra ; plusieurs nœuds reliés à la même Caméra 3D regardent la même scène.

use crate::{Contexte, Operateur, Params, Resultat, operateur};

#[derive(Default)]
struct Camera3d;

impl Operateur for Camera3d {
    fn temporel(&self, params: &Params<'_>) -> bool {
        params.float("rotation") != 0.0
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let p = ctx.params;
        Ok(Resultat::Canaux(vec![
            (
                "azimut".to_string(),
                p.float("azimut") + p.float("rotation") * ctx.temps,
            ),
            ("elevation".to_string(), p.float("elevation")),
            ("distance".to_string(), p.float("distance")),
            ("champ".to_string(), p.float("champ")),
            ("cible_x".to_string(), p.float("cible_x")),
            ("cible_y".to_string(), p.float("cible_y")),
            ("cible_z".to_string(), p.float("cible_z")),
        ]))
    }
}

operateur!("canaux.camera3d", Camera3d);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn la_rotation_automatique_anime_l_azimut() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = ajouter(&mut g, "canaux.camera3d");
        param(&mut g, c, "azimut", ParamValue::Float(10.0));
        param(&mut g, c, "rotation", ParamValue::Float(90.0));
        e.evaluate(g.graph(), 2.0, &[c]).unwrap();
        let canal = |nom: &str| e.canaux(c).iter().find(|(n, _)| n == nom).unwrap().1;
        assert!((canal("azimut") - 190.0).abs() < 1e-3, "{}", canal("azimut"));
        assert!((canal("distance") - 3.0).abs() < 1e-3);
    }
}
