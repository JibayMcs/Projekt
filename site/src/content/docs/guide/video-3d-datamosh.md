---
title: Vidéo, scène 3D, rétroaction et datamosh
description: Utiliser les nœuds Vidéo, Rendu 3D, Rétroaction et Datamosh.
sidebar:
  order: 7
---

Cette page explique comment se servir de quatre grands effets. Pas besoin de comprendre comment ils sont faits.

## Vidéo

Le nœud **Vidéo** (`texture.video`) lit un fichier vidéo et le donne comme image.

1. Déposez un fichier vidéo (mp4, mov, mkv, webm...) dans l'éditeur : un nœud **Vidéo** est créé. Ou bien ajoutez-le avec Tab et remplissez `fichier`.
2. Reliez sa `sortie` à une **Sortie écran**.

Les réglages utiles :

| Paramètre | Ce qu'il fait |
|---|---|
| `fichier` | le chemin de la vidéo, relatif au projet |
| `lecture` | lit ou met en pause |
| `boucle` | recommence à la fin |
| `vitesse` | de 0 à 8 fois la vitesse normale |
| `decalage` | décale le départ, en secondes |
| `mode_temps` | « Libre », ou « Calé sur l'horloge du projet » (la vidéo suit le temps du projet : pratique pour rendre une image identique à chaque fois) |
| `ajustement` | « Remplir », « Tout montrer » ou « Étirer » |
| `acceleration` | « Auto », « NVDEC (CUDA) », « D3D11VA », « VAAPI » ou « Logiciel » |

Laissez `acceleration` sur « Auto » : Projekt essaie la carte graphique, puis retombe sur le processeur si besoin. Si une vidéo pose problème, essayez « Logiciel ». En cas d'erreur, le nœud affiche le message et la sortie reste transparente. Voir [dépannage](../depannage/).

**Exemple.** Une vidéo de nuages en fond, un shader d'effet par-dessus : Vidéo, vers l'entrée `a` d'un nœud **Shader**, vers la Sortie.

## Scène 3D

Une scène 3D se compose comme une scène de théâtre : des objets, des lumières, une caméra, et un nœud qui prend la photo.

| Rôle | Nœud |
|---|---|
| Un objet | **Sphère** (`geometrie.sphere`), **Transformation 3D** (`geometrie.transformation`), **Instances** (`geometrie.instances`), **Fusion** (`geometrie.fusion`), ou **Import glTF** pour un modèle |
| Sa matière | **Matériau** (`geometrie.materiau`) |
| Une lumière | **Lumière** (`geometrie.lumiere`) |
| La caméra | **Caméra 3D** (`canaux.camera3d`) |
| La photo | **Rendu 3D** (`texture.rendu3d`) : sort une image (Texture) |

**Exemple : une planète qui brille.**

1. Ajoutez une **Sphère**, puis un **Matériau** relié à sa sortie.
2. Sur le Matériau, réglez `emission_couleur` (orange) et `emission_intensite` (par exemple 2). Une surface émissive brille même sans lumière.
3. Reliez la `sortie` du Matériau à l'entrée `objet1` d'un **Rendu 3D**.
4. Reliez la `sortie` du Rendu 3D à la Sortie écran.
5. Pour tourner autour : ajoutez une **Caméra 3D** et reliez-la à l'entrée `camera` du Rendu 3D. Faites bouger son `azimut` avec une modulation (un LFO ou le temps).

Autres réglages utiles :

- **Matériau** : `couleur`, `rugosite` (0 brillant, 1 mat). Une vidéo reliée à l'entrée `emission` ou `couleur` habille l'objet.
- **Lumière** : `genre` (Ambiante, Directionnelle, Ponctuelle), `couleur`, `intensite`, `direction`, `position`.
- **Rendu 3D** : `halo` (lueur autour des objets qui brillent), `brouillard`, `msaa` (bords plus doux), `fond`. Jusqu'à 16 objets et 4 lumières.

Des Instances permettent d'afficher des centaines de copies d'un objet pour presque le prix d'une seule.

## Rétroaction

Le nœud **Rétroaction** (`texture.retroaction`) donne l'image **précédente**. En la mélangeant à l'image actuelle, on crée des traînées, des échos, des tunnels.

Les réglages : `persistance` (en secondes, la durée des traînées, de 0 à 10), `reinitialiser` (efface l'historique) et `cible`.

**Recette pour une traînée.**

1. Placez un nœud **Composite** (`texture.composite`) : il superpose deux images (`dessous` et `dessus`) avec un `mode` (Normal, Addition, Écran, Éclaircir...) et une `opacite`.
2. Mettez votre image dans `dessus`, et envoyez la `sortie` du Composite vers la Sortie écran.
3. Ajoutez une **Rétroaction**. Dans son paramètre `cible`, indiquez le numéro du nœud Composite : la Rétroaction rend alors l'image que le Composite affichait à l'image précédente.
4. Reliez la `sortie` de la Rétroaction à l'entrée `dessous` du Composite (en passant, si vous voulez, par un petit shader qui assombrit l'image de 6 % à chaque tour).
5. Réglez `persistance` sur 0,5 : les mouvements laissent une queue d'une demi-seconde.

Le plus simple est de partir de l'exemple `examples/v3/retroaction.projekt` : un disque tourne, et sa trace est atténuée et légèrement tournée à chaque image. Ouvrez-le et regardez comment la Rétroaction est reliée.

## Datamosh

Le **datamosh** imite un défaut de la vidéo compressée : l'image cesse de se renouveler et les formes « coulent » le long du mouvement, comme de la peinture. Le nœud **Datamosh** (`texture.datamosh`) le produit.

1. Reliez une image (idéalement une vidéo qui bouge) à l'entrée `entree`.
2. Mettez `figer` à 1 : l'image se met à couler. À 0, elle est normale.
3. Réglez `amplification` (par exemple 4) : plus c'est haut, plus ça coule vite.

Les autres réglages : `intensite`, `taille_blocs` (8 x 8 ou 16 x 16), `melange` (garde une part de l'image réelle), `injection` (petits blocs nets qui reviennent au hasard), `lissage`, `qualite_mouvement`.

**Pour que ça réagisse à la musique** : faites repartir l'image sur chaque coup de grosse caisse. Liez `reinitialiser` à l'`attaque_basses` d'un **Analyse audio** : à chaque kick, l'image se reforme, puis se remet à couler.

Astuce : sur une vidéo, cochez `vecteurs_mouvement` dans le nœud **Vidéo** et reliez sa sortie `mouvement` à l'entrée `mouvement` du Datamosh. Le mouvement réel de la vidéo guide alors l'effet. Cela ne marche qu'en décodage logiciel. Sans cette liaison, Projekt devine le mouvement lui-même.

## Ensuite

[Sortie et performance](../sortie-performance/).
