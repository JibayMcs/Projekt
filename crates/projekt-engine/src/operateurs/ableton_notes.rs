//! `ableton.notes` : notes jouées sur un slot Ableton (`note` -1 = toutes).
//! Mode `Enveloppe` (0) : monte en `attaque`, tient, redescend en `relache` après le relâchement.
//! Mode `Frappe` (1) : 1 à chaque note, décroît en `relache` même si la note est tenue.
//! Canaux : `valeur` (la plus forte des notes), `velocite` et `note` (hauteur de cette note,
//! -1 si aucune note n'est active).

use crate::ableton::slot;
use crate::{Contexte, LinkSnapshot, Operateur, Params, Resultat, operateur};

/// Valeur, vélocité et hauteur de la note qui domine (`(0, 0, -1)` si aucune).
fn dominante(s: &LinkSnapshot, slot: u8, note: i32, frappe: bool, attaque: f32, relache: f32) -> (f32, f32, f32) {
    let Some(snap) = s.slot(slot) else { return (0.0, 0.0, -1.0) };
    snap.attacks()
        .iter()
        .filter(|a| note < 0 || a.note as i32 == note)
        .map(|a| {
            let hauteur = a.note as i32;
            let valeur = if frappe { s.hit(slot, hauteur, relache) } else { s.note(slot, hauteur, attaque, relache) };
            (valeur, a.velocity, a.note as f32)
        })
        .fold((0.0, 0.0, -1.0), |meilleure, c| if c.0 > meilleure.0 { c } else { meilleure })
}

#[derive(Default)]
struct Notes;

impl Operateur for Notes {
    fn temporel(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let p = ctx.params;
        let (valeur, velocite, hauteur) = match ctx.ableton {
            Some(s) => {
                dominante(s, slot(&p), p.entier("note"), p.entier("mode") == 1, p.float("attaque"), p.float("relache"))
            }
            None => (0.0, 0.0, -1.0),
        };
        Ok(Resultat::Canaux(vec![
            ("valeur".to_string(), valeur),
            ("velocite".to_string(), velocite),
            ("note".to_string(), hauteur),
        ]))
    }
}

operateur!("ableton.notes", Notes);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue, registry};
    use std::time::{Duration, Instant};

    fn assert_proche(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn canal(e: &crate::Engine, n: NodeId, nom: &str) -> f32 {
        e.canaux(n).iter().find(|(k, _)| k == nom).unwrap().1
    }

    /// Nœud `ableton.notes` sur le slot 1, note -1 (toutes), enveloppe attaque 1 s, relâche 1 s.
    fn montage(g: &mut History, mode: i32) -> NodeId {
        let n = ajouter(g, "ableton.notes");
        crate::tests::entier(g, n, "mode", mode);
        param(g, n, "attaque", ParamValue::Float(1.0));
        param(g, n, "relache", ParamValue::Float(1.0));
        n
    }

    #[test]
    fn categorie_et_libelle_francais() {
        let k = registry().get("ableton.notes").unwrap();
        assert_eq!(k.categorie, "Ableton");
        assert_eq!(k.libelle, "Ableton notes");
    }

    #[test]
    fn enveloppe_monte_tient_et_redescend() {
        let Some(mut e) = moteur() else { return };
        let t0 = Instant::now();
        let mut g = History::new(Graph::new());
        let n = montage(&mut g, 0);
        // Note 60 à vélocité 0,5 à t=0, relâchée à t=2 s.
        // Seuls les messages déjà arrivés à l'instant de lecture font partie de l'état.
        let etat = |lecture: Duration| {
            let mut messages = vec![(Duration::ZERO, msg_note(1, 60, 0.5))];
            if lecture >= Duration::from_secs(2) {
                messages.push((Duration::from_secs(2), msg_note_off(1, 60)));
            }
            ableton_simule(t0, &messages, lecture)
        };
        e.set_ableton(Some(etat(Duration::from_millis(500))));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        // Attaque à mi-course : 0,5 × 0,5 = 0,25 ; vélocité et hauteur de la note.
        assert_proche(canal(&e, n, "valeur"), 0.25);
        assert_proche(canal(&e, n, "velocite"), 0.5);
        assert_proche(canal(&e, n, "note"), 60.0);

        e.set_ableton(Some(etat(Duration::from_secs(2) + Duration::from_millis(500))));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        // Relâchée à t=2 s, redescend en 1 s : à 2,5 s, pic 0,5 × moitié restante 0,5 = 0,25.
        assert_proche(canal(&e, n, "valeur"), 0.25);
        assert_proche(canal(&e, n, "note"), 60.0);

        e.set_ableton(Some(etat(Duration::from_secs(3))));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "valeur"), 0.0);
        assert_proche(canal(&e, n, "note"), -1.0);
    }

    #[test]
    fn filtre_de_note_et_de_slot() {
        let Some(mut e) = moteur() else { return };
        let t0 = Instant::now();
        let mut g = History::new(Graph::new());
        let n = montage(&mut g, 0);
        let etat = ableton_simule(
            t0,
            &[(Duration::ZERO, msg_note(1, 60, 1.0)), (Duration::ZERO, msg_note(2, 64, 1.0))],
            Duration::from_secs(1),
        );
        e.set_ableton(Some(etat.clone()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "valeur"), 1.0);
        // Slot 1 seulement : la note 64 (slot 2) n'apparaît pas.
        param(&mut g, n, "note", ParamValue::Int(64));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "valeur"), 0.0);
        assert_proche(canal(&e, n, "note"), -1.0);
        param(&mut g, n, "note", ParamValue::Int(60));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "valeur"), 1.0);
        assert_proche(canal(&e, n, "note"), 60.0);
        // Slot 2 : la note 64 est là, la 60 non.
        param(&mut g, n, "slot", ParamValue::Int(2));
        param(&mut g, n, "note", ParamValue::Int(-1));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "note"), 64.0);
    }

    #[test]
    fn frappe_decroit_meme_si_la_note_est_tenue() {
        let Some(mut e) = moteur() else { return };
        let t0 = Instant::now();
        let mut g = History::new(Graph::new());
        let n = montage(&mut g, 1);
        // Frappe à vélocité 1 ; la note reste tenue. Relâche 1 s.
        let etat = ableton_simule(t0, &[(Duration::ZERO, msg_note(1, 36, 1.0))], Duration::from_millis(250));
        e.set_ableton(Some(etat));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "valeur"), 0.75);
        assert_proche(canal(&e, n, "velocite"), 1.0);
        e.set_ableton(Some(ableton_simule(t0, &[(Duration::ZERO, msg_note(1, 36, 1.0))], Duration::from_secs(2))));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "valeur"), 0.0);
    }

    #[test]
    fn sans_etat_ableton_valeurs_neutres() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let n = montage(&mut g, 0);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "valeur"), 0.0);
        assert_proche(canal(&e, n, "velocite"), 0.0);
        assert_proche(canal(&e, n, "note"), -1.0);
        assert!(e.erreur(n).is_none());
    }
}
