---
title: Particules 3D
description: "Jusqu'à un million de particules sur la carte graphique : émission, forces, collisions, rendu en points, sprites, traits ou maillages."
sidebar:
  order: 32
  hidden: true
---

Le nœud **Particules 3D** (`geometry.particles`) simule des particules sur la carte graphique, jusqu'à un million. Sa sortie est une géométrie : reliez-la à un **Rendu 3D**, seule ou avec d'autres objets.

## Le premier jet

1. Ajoutez **Particules 3D**, reliez sa sortie à `object1` d'un **Rendu 3D**, puis à la sortie écran.
2. Réglez **Débit** (naissances par seconde), **Durée de vie**, **Vitesse de départ**, **Demi-angle du cône** et **Gravité**.
3. **Rafale** ajoute **Particules par rafale** à chaque front montant : liez-la à un kick.

Les particules naissent d'une forme (point, sphère, boîte, disque) ou d'une géométrie reliée à `emitter` : sa surface, ses sommets ou ses points, avec au besoin sa couleur (**Couleur héritée**) et ses normales (**Vitesse le long de la normale**). Déplacez un émetteur relié avec **Transformation 3D**. Quand le débit et la durée de vie demandent plus que le **Nombre maximal de particules**, les plus anciennes sont remplacées et le nœud avertit.

## Forces et collisions

Chaînez des nœuds **Force de particules** et **Collision de particules** par leur entrée `forces`, dans n'importe quel ordre, jusqu'à l'entrée `forces` de Particules 3D. Un autre nœud de géométrie intercalé dans la chaîne met le nœud suivant en erreur.

| Force | Effet |
|---|---|
| Attracteur ponctuel, en ligne | attire vers un point ou un axe (intensité négative : repousse) |
| Vortex | tourne autour de l'axe ; ajoutez un attracteur en ligne et de la traînée pour les retenir |
| Vent | amène la vitesse vers une direction |
| Turbulence | mouvements tourbillonnants |
| Ressort | ramène vers la position de naissance |
| Champ de vitesse | suit l'image reliée à `field`, par exemple la sortie `velocity` d'un [Fluide](../simulations/) (même format des deux côtés) |
| Code WGSL | votre propre force, `fn force(p: Particle) -> vec3<f32>` |

Une force peut se limiter à une sphère, un cylindre ou une boîte, avec une atténuation vers le bord. **Intensité** est le réglage à lier à un kick ou à une macro.

Les **collisions** sont un plan, une sphère ou une boîte, avec **Rebond**, **Friction**, **Distance à la surface**, **Garder les particules à l'intérieur** et **Tuer au contact**. Il n'y a pas de collision contre un maillage quelconque ni entre particules.

Limites par système : 16 forces, 16 collisions, 4 champs de vitesse, 4 codes différents. Les boucles du code sont [protégées](../shader/#boucles-infinies) (2 048 itérations par particule et par pas).

## Rendu

- **Points nets** ou **Sprites doux**, mélange **Additif** ou **Alpha**.
- **Teinte à la naissance** et **en fin de vie**, taille à la naissance et en fin de vie, apparition et disparition. L'entrée `gradient` colore selon l'âge (de gauche à droite).
- L'entrée `sprite` remplace le disque par votre image (carrée).
- **Étirement selon la vitesse** fait des traits.
- **Tri de l'arrière vers l'avant** pour les sprites en alpha (un million au plus par objet).
- Une géométrie reliée à `instance` est dessinée à la place de chaque particule : un million de cubes éclairés, orientés selon leur vitesse. Ces maillages projettent et reçoivent des ombres ; les sprites et les points, non.

Sur une RTX 4070 portable à 1920 x 1080, un million de particules coûte environ 0,5 ms à simuler (1,5 ms avec forces et collisions) et 3 à 8 ms à dessiner en sprites ; 18 ms avec un cube par particule. De grosses particules superposées coûtent bien plus.

## Ce qui accepte des particules

**Transformation 3D**, **Matériau**, **Instances** et **Rendu 3D**. Les autres nœuds de géométrie (Fusion, déformations, nœuds de points...) refusent les particules avec un message.
