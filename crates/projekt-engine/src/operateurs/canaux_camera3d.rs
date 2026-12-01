//! `channels.camera3d` : canaux `azimut` (animé par la rotation automatique), `elevation`,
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
                "azimuth".to_string(),
                p.float("azimuth") + p.float("rotation") * ctx.temps,
            ),
            ("elevation".to_string(), p.float("elevation")),
            ("distance".to_string(), p.float("distance")),
            ("fov".to_string(), p.float("fov")),
            ("target_x".to_string(), p.float("target_x")),
            ("target_y".to_string(), p.float("target_y")),
            ("target_z".to_string(), p.float("target_z")),
        ]))
    }
}

operateur!("channels.camera3d", Camera3d);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn la_rotation_automatique_anime_l_azimut() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = ajouter(&mut g, "channels.camera3d");
        param(&mut g, c, "azimuth", ParamValue::Float(10.0));
        param(&mut g, c, "rotation", ParamValue::Float(90.0));
        e.evaluate(g.graph(), 2.0, &[c]).unwrap();
        let canal = |nom: &str| e.canaux(c).iter().find(|(n, _)| n == nom).unwrap().1;
        assert!((canal("azimuth") - 190.0).abs() < 1e-3, "{}", canal("azimuth"));
        assert!((canal("distance") - 3.0).abs() < 1e-3);
    }
}
