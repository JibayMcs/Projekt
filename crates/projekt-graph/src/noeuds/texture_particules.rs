//! Particules GPU : jusqu'à un million de particules émises depuis la luminance d'une texture.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn flottant(id: &str, libelle: &str, defaut: f32, min: f32, max: f32) -> ParamDef {
    ParamDef::new(id, libelle, ParamValue::Float(defaut)).plage(min, max)
}

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.particules", "Particules", "Texture")
        .avec_entree("emission", PortType::Texture)
        .avec_entree_optionnelle("champ", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        // Population et émission.
        .avec_parametre(ParamDef::new("nombre", "Nombre de particules", ParamValue::Int(100_000)).plage(1000.0, 1_000_000.0))
        .avec_parametre(flottant("taux", "Taux d'émission (particules par seconde)", 30_000.0, 0.0, 2_000_000.0))
        .avec_parametre(flottant("seuil", "Seuil de luminance d'émission", 0.05, 0.0, 0.99))
        .avec_parametre(flottant("contraste", "Contraste d'émission (puissance)", 1.0, 0.1, 8.0))
        .avec_parametre(flottant("vie", "Durée de vie (s)", 3.0, 0.05, 30.0).unite("s"))
        .avec_parametre(flottant("vie_alea", "Variation de la durée de vie", 0.3, 0.0, 1.0))
        .avec_parametre(flottant("vitesse", "Vitesse initiale", 0.05, 0.0, 2.0))
        .avec_parametre(flottant("vitesse_alea", "Variation de la vitesse initiale", 0.5, 0.0, 1.0))
        // Forces.
        .avec_parametre(flottant("bruit_force", "Bruit curl : force", 0.3, 0.0, 5.0))
        .avec_parametre(flottant("bruit_echelle", "Bruit curl : échelle", 2.0, 0.1, 20.0))
        .avec_parametre(flottant("bruit_vitesse", "Bruit curl : vitesse d'animation", 0.3, -5.0, 5.0))
        .avec_parametre(flottant("gravite_x", "Gravité horizontale", 0.0, -3.0, 3.0))
        .avec_parametre(flottant("gravite_y", "Gravité verticale (positive vers le bas)", 0.0, -3.0, 3.0))
        .avec_parametre(flottant("attracteur_x", "Point d'attraction : x (0 à 1)", 0.5, 0.0, 1.0))
        .avec_parametre(flottant("attracteur_y", "Point d'attraction : y (0 à 1)", 0.5, 0.0, 1.0))
        .avec_parametre(flottant("attraction", "Attraction vers le point (négatif : répulsion)", 0.0, -5.0, 5.0))
        .avec_parametre(flottant("trainee", "Traînée (freinage)", 0.5, 0.0, 10.0))
        .avec_parametre(flottant("champ_force", "Champ de vitesse : force", 1.0, -10.0, 10.0))
        .avec_parametre(flottant("champ_decalage", "Champ de vitesse : décalage (0,5 pour une image 8 bits)", 0.0, 0.0, 1.0))
        // Explosion : front montant au-dessus de 0,5 (ex. attaque d'un kick).
        .avec_parametre(flottant("explosion", "Explosion (se déclenche en passant au-dessus de 0,5)", 0.0, 0.0, 1.0))
        .avec_parametre(
            ParamDef::new("explosion_nombre", "Explosion : particules émises", ParamValue::Int(50_000)).plage(0.0, 1_000_000.0),
        )
        .avec_parametre(flottant("explosion_vitesse", "Explosion : vitesse", 0.6, 0.0, 4.0))
        // Rendu.
        .avec_parametre(ParamDef::new("rendu", "Rendu", ParamValue::Int(1)).choix(&["Points", "Sprites doux"]))
        .avec_parametre(flottant("taille_debut", "Taille à la naissance (pixels)", 4.0, 1.0, 64.0))
        .avec_parametre(flottant("taille_fin", "Taille à la mort (pixels)", 2.0, 1.0, 64.0))
        .avec_parametre(flottant("fondu_entree", "Fondu d'apparition (part de la vie)", 0.1, 0.0, 1.0))
        .avec_parametre(flottant("fondu_sortie", "Fondu de disparition (part de la vie)", 0.5, 0.0, 1.0))
        .avec_parametre(flottant("intensite", "Intensité", 0.6, 0.0, 20.0))
}

definir_noeud!(definition);
