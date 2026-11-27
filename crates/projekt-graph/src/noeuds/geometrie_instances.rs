//! Instances : copie une géométrie sur une grille, un cercle, une sphère, des positions
//! aléatoires ou des orbites (planètes, pendules). Le maillage reste partagé : seules les
//! matrices et les couleurs des instances sont calculées.

use super::geometrie_commun::{avec_apercu, entier, flottant, nouveau};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    avec_apercu(
        nouveau("geometrie.instances", "Instances")
            .avec_entree("entree", PortType::Geometrie)
            .avec_parametre(
                ParamDef::new("disposition", "Disposition", ParamValue::Int(0))
                    .choix(&["Grille", "Cercle", "Sphère", "Aléatoire", "Orbites"]),
            )
            .avec_parametre(entier("nombre", "Nombre (cercle, sphère, aléatoire, orbites ; 1 à 100000)", 12, 1, 100_000))
            .avec_parametre(entier("grille_x", "Grille : copies en X (1 à 200)", 4, 1, 200))
            .avec_parametre(entier("grille_y", "Grille : copies en Y (1 à 200)", 1, 1, 200))
            .avec_parametre(entier("grille_z", "Grille : copies en Z (1 à 200)", 4, 1, 200))
            .avec_parametre(flottant("espacement", "Grille : espacement", 2.0, 0.0, 1000.0))
            .avec_parametre(flottant("rayon", "Rayon (cercle, sphère, aléatoire, première orbite)", 3.0, 0.0, 10000.0))
            .avec_parametre(entier("graine", "Graine du hasard", 1, 0, 1_000_000))
            .avec_parametre(flottant("echelle", "Échelle de chaque copie", 1.0, 0.0, 1000.0))
            .avec_parametre(flottant("variation_echelle", "Variation d'échelle au hasard (0 à 1)", 0.0, 0.0, 1.0))
            .avec_parametre(
                ParamDef::new("orientation", "Tourner les copies vers le centre", ParamValue::Bool(false)),
            )
            .avec_parametre(ParamDef::new("couleur", "Couleur de la première copie", ParamValue::Couleur([1.0, 1.0, 1.0, 1.0])))
            .avec_parametre(ParamDef::new("couleur_fin", "Couleur de la dernière copie", ParamValue::Couleur([1.0, 1.0, 1.0, 1.0])))
            .avec_parametre(
                ParamDef::new("mouvement", "Orbites : mouvement", ParamValue::Int(0)).choix(&["Orbite", "Pendule"]),
            )
            .avec_parametre(flottant("pas_rayon", "Orbites : écart de rayon entre deux copies", 1.0, 0.0, 10000.0))
            .avec_parametre(
                flottant("vitesse", "Orbites : vitesse de la première copie (degrés par seconde)", 30.0, -3600.0, 3600.0)
                    .unite("°/s"),
            )
            .avec_parametre(flottant("loi_vitesse", "Orbites : exposant du rayon sur la vitesse (1,5 : Képler)", 1.5, 0.0, 4.0))
            .avec_parametre(
                flottant("inclinaison", "Orbites : inclinaison maximale (degrés)", 0.0, 0.0, 180.0).unite("°"),
            )
            .avec_parametre(
                flottant("amplitude", "Pendule : amplitude (degrés)", 45.0, 0.0, 180.0).unite("°"),
            ),
    )
}

definir_noeud!(definition);
