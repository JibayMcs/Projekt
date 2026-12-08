---
title: Vidéo, scène 3D, rétroaction et datamosh
description: Utiliser les nœuds Vidéo, Rendu 3D, Rétroaction et Datamosh.
sidebar:
  order: 7
---

Cette page explique comment se servir de quatre grands effets. Pas besoin de comprendre comment ils sont faits.

## Vidéo

Le nœud **Vidéo** (`texture.video`) lit un fichier vidéo et le donne comme image.

1. Déposez un fichier vidéo (mp4, mov, mkv, webm...) dans l'éditeur : un nœud **Vidéo** est créé. Ou bien ajoutez-le avec Tab et remplissez `file`.
2. Reliez sa `output` à une **Sortie écran**.

Les réglages utiles :

| Paramètre | Ce qu'il fait |
|---|---|
| `file` | le chemin de la vidéo, relatif au projet |
| `playing` | lit ou met en pause |
| `loop` | recommence à la fin |
| `speed` | de -8 à 8 fois la vitesse normale ; une valeur négative lit à l'envers |
| `offset` | décale le départ, en secondes (ou en mesures avec le transport d'Ableton) |
| `time_mode` | « Libre », « Calé sur l'horloge du projet » (la vidéo suit le temps du projet : pratique pour rendre une image identique à chaque fois) ou « Transport d'Ableton » |
| `offset_unit` | avec « Transport d'Ableton » : `offset` compté en « Secondes » ou en « Mesures » |
| `fit` | « Remplir », « Tout montrer » ou « Étirer » |
| `acceleration` | « Auto », « NVDEC (CUDA) », « D3D11VA », « VAAPI » ou « Logiciel » |
| `cache_mb` | mémoire vive gardée pour les images déjà décodées (256 Mo par défaut, 0 pour s'en passer) |

Laissez `acceleration` sur « Auto » : Projekt essaie la carte graphique, puis retombe sur le processeur si besoin. Si une vidéo pose problème, essayez « Logiciel ». En cas d'erreur, le nœud affiche le message et la sortie reste transparente. Voir [dépannage](../depannage/).

**Exemple.** Une vidéo de nuages en fond, un shader d'effet par-dessus : Vidéo, vers l'entrée `a` d'un nœud **Shader**, vers la Sortie.

### Lire à l'envers et rembobiner

Mettez `speed` à -1 pour lire la vidéo à l'envers. Avec `loop` coché, elle repart de la fin quand elle arrive au début. Sans `loop`, mettez dans `offset` la seconde d'où partir : sinon la vidéo reste sur sa première image.

Vous pouvez aussi garder `speed` positif et faire reculer `offset` avec des [clés d'animation](../canaux-avances/) pour un effet de rembobinage.

Les images déjà vues restent en mémoire : un aller-retour court ne coûte presque rien. Augmentez `cache_mb` pour des retours plus longs. Pour se repérer : une seconde de vidéo 1920x1080 à 30 images par seconde pèse environ 93 Mo. Chaque nœud Vidéo a son propre cache, et la lecture à l'envers prend un peu de mémoire en plus (au moins 128 Mo). C'est de la mémoire vive, pas celle de la carte graphique.

Une vidéo dont les images clés sont très espacées reste plus lourde à lire à l'envers. Si elle saccade, réencodez-la avec une image clé par seconde, par exemple `ffmpeg -i source.mp4 -g 30 sortie.mp4` pour une vidéo à 30 images par seconde.

### Suivre le transport d'Ableton

Avec `time_mode` sur « Transport d'Ableton », la vidéo suit la tête de lecture de Live : sa position vaut le temps du morceau multiplié par `speed`, plus `offset`. Il faut [Projekt Link](../../musique/ableton-link/) dans le Set.

- Quand Live s'arrête, l'image se fige. Elle ne bouge plus, même si vous déplacez la tête de lecture, jusqu'à la reprise.
- Le temps du morceau est calculé avec le tempo actuel : si le tempo change en cours de route, la position de la vidéo change avec lui.
- Avec `offset_unit` sur « Mesures », `offset` se compte en mesures du morceau : avec `loop` décoché, -8 fait démarrer la vidéo à la neuvième mesure.
- Sans Ableton, la vidéo reste sur l'image donnée par `offset`.

## Scène 3D

Une scène 3D se compose comme une scène de théâtre : des objets, des lumières, une caméra, et un nœud qui prend la photo.

| Rôle | Nœud |
|---|---|
| Un objet | **Sphère** (`geometry.sphere`), **Transformation 3D** (`geometry.transform`), **Instances** (`geometry.instances`), **Fusion** (`geometry.merge`), ou **Import glTF** pour un modèle |
| Sa matière | **Matériau** (`geometry.material`) |
| Une lumière | **Lumière** (`geometry.light`) |
| La caméra | **Caméra 3D** (`channels.camera3d`) |
| La photo | **Rendu 3D** (`texture.render3d`) : sort une image (Texture) |

**Exemple : une planète qui brille.**

1. Ajoutez une **Sphère**, puis un **Matériau** relié à sa sortie.
2. Sur le Matériau, réglez `emission_color` (orange) et `emission_intensity` (par exemple 2). Une surface émissive brille même sans lumière.
3. Reliez la `output` du Matériau à l'entrée `objet1` d'un **Rendu 3D**.
4. Reliez la `output` du Rendu 3D à la Sortie écran.
5. Pour tourner autour : ajoutez une **Caméra 3D** et reliez-la à l'entrée `camera` du Rendu 3D. Faites bouger son `azimuth` avec une modulation (un LFO ou le temps). Pour placer la caméra à la souris ou la animer par images clés, voir [Caméra 3D et cadrage](../camera-3d-et-cadrage/).

Autres réglages utiles :

- **Matériau** : `color`, `roughness` (0 brillant, 1 mat). Une vidéo reliée à l'entrée `emission` ou `color` habille l'objet.
- **Lumière** : `type` (Ambiante, Directionnelle, Ponctuelle), `color`, `intensity`, `direction`, `position`.
- **Rendu 3D** : `halo` (lueur autour des objets qui brillent), `fog`, `msaa` (bords plus doux), `background`. Jusqu'à 4 lumières ; le nombre d'objets n'est pas limité : une nouvelle entrée `object17`, `object18`... apparaît quand les précédentes sont prises.

Des Instances permettent d'afficher des centaines de copies d'un objet pour presque le prix d'une seule. Chaque copie peut avoir sa position, son décalage d'instant et sa valeur : voir [Instances](../3d-formes-texte-materiaux/#instances--une-copie-pas-comme-les-autres).

## Rétroaction

Le nœud **Rétroaction** (`texture.feedback`) donne l'image **précédente**. En la mélangeant à l'image actuelle, on crée des traînées, des échos, des tunnels.

Les réglages : `persistence` (en secondes, la durée des traînées, de 0 à 10), `reset` (efface l'historique) et `target`.

**Recette pour une traînée.**

1. Placez un nœud **Composite** (`texture.composite`) : il superpose deux images (`dessous` et `dessus`) avec un `mode` (Normal, Addition, Écran, Éclaircir...) et une `opacity`.
2. Mettez votre image dans `dessus`, et envoyez la `output` du Composite vers la Sortie écran.
3. Ajoutez une **Rétroaction**. Dans son paramètre `target`, indiquez le numéro du nœud Composite : la Rétroaction rend alors l'image que le Composite affichait à l'image précédente.
4. Reliez la `output` de la Rétroaction à l'entrée `dessous` du Composite (en passant, si vous voulez, par un petit shader qui assombrit l'image de 6 % à chaque tour).
5. Réglez `persistence` sur 0,5 : les mouvements laissent une queue d'une demi-seconde.

Pour une traînée qui tourne, glissez entre la Rétroaction et le Composite un shader qui atténue l'image et la fait pivoter un peu à chaque tour : un disque qui tourne laisse alors une trace en spirale.

## Datamosh

Le **datamosh** imite un défaut de la vidéo compressée : l'image cesse de se renouveler et les formes « coulent » le long du mouvement, comme de la peinture. Le nœud **Datamosh** (`texture.datamosh`) le produit.

1. Reliez une image (idéalement une vidéo qui bouge) à l'entrée `input`.
2. Mettez `freeze` à 1 : l'image se met à couler. À 0, elle est normale.
3. Réglez `amplification` (par exemple 4) : plus c'est haut, plus ça coule vite.

Les autres réglages : `intensity`, `block_size` (8 x 8 ou 16 x 16), `blend` (garde une part de l'image réelle), `injection` (petits blocs nets qui reviennent au hasard), `smoothing`, `motion_quality`.

**Pour que ça réagisse à la musique** : faites repartir l'image sur chaque coup de grosse caisse. Liez `reset` à l'`bass_attack` d'un **Analyse audio** : à chaque kick, l'image se reforme, puis se remet à couler.

Astuce : sur une vidéo, cochez `motion_vectors` dans le nœud **Vidéo** et reliez sa sortie `motion` à l'entrée `motion` du Datamosh. Le mouvement réel de la vidéo guide alors l'effet. Cela ne marche qu'en décodage logiciel. Sans cette liaison, Projekt devine le mouvement lui-même.

## Ensuite

[Sortie et performance](../sortie-performance/).
