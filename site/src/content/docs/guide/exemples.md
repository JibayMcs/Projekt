---
title: Exemples fournis
description: Les projets livrés avec Projekt et ce que chacun montre.
sidebar:
  order: 9
---

Les exemples sont dans le dossier `examples/v3` de Projekt. Ouvrez-les depuis l'accueil, ou par **Fichier**, **Ouvrir…**. Modifiez-les sans crainte, et utilisez « Enregistrer sous » pour garder vos versions à part.

## Pour débuter

| Projet | Ce qu'il montre |
|---|---|
| `demo.projekt` | Le plus simple. Un **Bruit**, un shader **Ondes**, un **Mélange** et une **Sortie**. À ouvrir en premier ([Premier projet](../premier-projet/)). |
| `retroaction.projekt` | Une traînée. Un disque de bruit tourne, la **Rétroaction** garde sa trace, qui s'atténue et tourne un peu à chaque image. |
| `glsl.projekt` | Le nœud **GLSL** : des orbites de pendules dessinées par un seul shader. |

## Avec la vidéo

### Le Soleil (`soleil.projekt`)

Un clip construit sur une vidéo du Soleil. Il montre comment garder un grand projet lisible avec trois **composants** :

- **Source (Soleil ou repli)** : la vidéo sur un bruit orangé. Sans fichier vidéo, le nœud signale l'erreur et le bruit orangé s'affiche seul : le projet marche quand même.
- **Lignes de niveau** : des contours qui défilent sur le grain de la vidéo, au rythme des médiums de la musique.
- **Disque solaire** : une incrustation par luminance qui isole le disque.

Autour : une caméra orbitale, un relief 3D en sphère, des particules, et un **datamosh** qui fige l'image sur les attaques des basses.

![Le projet Soleil dans l'éditeur](../../../assets/guide/soleil.png)

**Important :** la vidéo `media/soleil.mp4` n'est pas fournie (elle est lourde). Le fichier `examples/v3/media/LISEZMOI.md` explique où la télécharger (NASA, domaine public) : placez-la dans `examples/v3/media/` sous le nom `soleil.mp4`.

La musique est analysée à partir du **son joué par la machine** : lancez un morceau dans un autre lecteur pendant que Projekt tourne. Voir la section [Son et Ableton](../../musique/).

### Deus Ex Solaris (`deus-ex-solaris.projekt`)

Le même Soleil, cette fois avec un shader qui réagit à tout : les basses, les médiums, les aigus et leurs attaques animent le plasma, la couronne et le vent solaire, dans un clip complet. C'est l'exemple de ce qu'on peut faire avec un seul **Shader** piloté par des canaux audio : `p1` à `p8` reçoivent la montée, les basses, les attaques, etc. Le fichier `deus-ex-solaris.wgsl` est le code du shader, à lire pour apprendre.

Une variante, `deus-ex-solaris-live.projekt`, est pilotée par **Ableton Live** plutôt que par le son de la machine.

Sous Windows, l'archive « Deus Ex Solaris » fournit un fichier `Lancer Deus Ex Solaris.bat` : double-cliquez dessus, jouez le morceau fourni dans un lecteur, passez en plein écran.

## Avec la 3D

| Projet | Ce qu'il montre |
|---|---|
| `scene-3d-audio.projekt` | Une scène 3D (Sphère, Matériau, Rendu 3D) pilotée par un **Lecteur audio** qui joue `audio/ton.wav`. |
| `systeme-solaire-3d.projekt` | Un voyage dans un système de soleils, entièrement en nœuds 3D, sans shader. Une caméra fait le tour du système, le Soleil gonfle avec les basses, des planètes et 34 billes tournent sur leurs orbites. La source de musique se choisit parmi Ableton, un fichier ou un clic de 120 BPM. |

## Les nœuds de la version 0.4

| Projet | Ce qu'il montre |
|---|---|
| `p1-showcase.projekt` | Un **Texte** et une **Forme** en étoile sur un fond dégradé, un **Bloom**, un **Miroir** en kaléidoscope et un **Cache temporel**. Un **Tempo** relié à un **Compteur** pilote un **Sélecteur de textures** qui alterne entre l'écho, le titre et le kaléidoscope. |

![Le projet p1-showcase](../../../assets/guide/p1-showcase.png)

Voir [Texte et formes](../texte-et-formes/), [Lumière et halo](../lumiere-et-halo/), [Temps et sélection](../temps-et-selection/) et [Logique et tempo](../logique-et-tempo/).

## Les nœuds de la version 0.5

| Projet | Ce qu'il montre |
|---|---|
| `p2-showcase.projekt` | Un **Texte 3D** « P2 » en **fil de fer** qui tourne, calé par des **Clés d'animation** sur la position d'un **Lecteur audio**, devant un tore ; une **Occlusion ambiante** puis une **Convolution** en netteté. Par-dessus, un **Flux optique** sur une vidéo, répété par des **Tuiles**. Il lit `media/p2-flux.mp4` (voir `examples/v3/media/LISEZMOI.md`). |

![Le projet p2-showcase](../../../assets/guide/p2-showcase.png)

Voir [Image avancée](../image-avancee/), [Canaux avancés](../canaux-avances/), [3D : formes, texte et matériaux](../3d-formes-texte-materiaux/) et [Enregistrer et exporter une vidéo](../enregistrer-exporter-video/).

## Avec Ableton Live

| Projet | Ce qu'il montre |
|---|---|
| `pendules-ableton.projekt` | Des pendules dont la position suit le transport d'Ableton (`p1` lié au canal `beats` du nœud **Ableton transport**). Une note de Live donne une impulsion, une macro règle la traînée. |
| `voyage.projekt` | Un voyage dans un système solaire, piloté par Ableton, section par section d'un morceau. |

Sans Live, ces projets s'ouvrent quand même, avec des valeurs neutres (par exemple, les pendules sont alignés et l'image est presque noire). Pour voir un instant précis sans Live :

```
projekt --snapshot examples/v3/pendules-ableton.projekt pendules.png --snapshot-position 300
```

## Comment s'en servir

1. Ouvrez un exemple et **cliquez sur chaque nœud** : le panneau de droite dit ce qu'il règle.
2. Déliez un nœud (clic droit, « Délier les entrées ») puis Ctrl+Z : l'image change, vous voyez ce qu'il apportait.
3. Copiez un composant dans un projet à vous : sélectionnez-le, **Ctrl+C**, puis **Ctrl+V** dans l'autre projet.
