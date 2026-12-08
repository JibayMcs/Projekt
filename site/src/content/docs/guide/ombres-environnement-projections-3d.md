---
title: Ombres, environnement et projections 3D
description: "Projecteurs et ombres portées, éclairage par une image HDR et ciel, matériaux métalliques, rendu 360, fisheye et cubemap pour les dômes et la VR."
sidebar:
  order: 27
  hidden: true
---

Cette page complète [3D : formes, texte et matériaux](../3d-formes-texte-materiaux/). Tout se règle sur les nœuds **Lumière**, **Matériau** et **Rendu 3D** (`texture.render3d`).

## Projecteurs et ombres portées

La **Lumière** propose un nouveau `type`, **Projecteur (spot)** : un cône de lumière placé à `position` et tourné vers `direction`. `spot_angle` règle son ouverture et `spot_blend` adoucit son bord (0 : net).

Pour les ombres, cochez `cast_shadows` sur une lumière **directionnelle** ou un **projecteur** (les lumières ambiante et ponctuelle n'en ont pas).

| Réglage de la lumière | Effet |
|---|---|
| `shadow_resolution` | finesse de l'ombre : 512, 1024, 2048 ou 4096 |
| `shadow_softness` | adoucit le bord (0 : net) |
| `shadow_bias` | à augmenter si des rayures sombres apparaissent, à baisser si l'ombre se décolle de l'objet |

Chaque **Matériau** choisit si son objet projette une ombre (`cast_shadows`) et s'il en reçoit (`receive_shadows`).

Si l'ombre d'une lumière directionnelle manque de précision, décochez `cast_shadows` sur le grand sol : il reçoit toujours les ombres, et la précision se concentre sur les objets. Les Gaussian splats ne projettent ni ne reçoivent d'ombre.

## Éclairage d'environnement et ciel

Reliez une image panoramique 360 (équirectangulaire) à l'entrée `environment` du **Rendu 3D** : elle éclaire les objets et se reflète dessus. Un fichier `.hdr` ou `.exr` chargé par le nœud **Image** donne le résultat le plus riche, mais n'importe quelle texture du projet convient, même animée.

| Réglage du Rendu 3D | Effet |
|---|---|
| `environment_intensity` | force de la lumière de l'environnement |
| `environment_rotation` | tourne l'environnement autour de la verticale |
| `environment_background` | affiche l'environnement en fond (ciel), sinon la couleur de fond |

Avec un environnement, l'éclairage par défaut disparaît ; vos lumières s'ajoutent à lui.

Sur le **Matériau**, `metallic` (0 à 1) transforme la surface en métal. Avec une faible rugosité, il reflète le ciel comme un chrome.

## Projections 360 : dômes et VR

Le réglage `projection` du **Rendu 3D** permet de filmer la scène dans toutes les directions depuis la caméra.

| `projection` | Image produite |
|---|---|
| **Perspective** | la caméra habituelle |
| **Équirectangulaire 360** | panorama complet, à rendre en 2:1 (par exemple 4096 x 2048) |
| **Fisheye (dôme)** | disque pour un dôme, `fisheye_angle` de 180 à 360° |
| **Cubemap en croix** | les six faces d'un cube, en grille 4 x 3 |

Les trois modes 360 coûtent environ six rendus : surveillez la [performance](../sortie-performance/).

## Convertir une image 360

Le nœud **Projection 360** (`texture.projection`) convertit une image déjà faite, par exemple une vidéo 360. Choisissez la projection de l'entrée (`source`) et celle de la sortie (`projection`), puis orientez le regard avec `yaw` (droite), `pitch` (haut) et `roll`.

- Vidéo 360 sur un écran normal : `source` Équirectangulaire, `projection` Perspective, `fov` autour de 70.
- Vidéo 360 dans un dôme : `source` Équirectangulaire, `projection` Fisheye.
