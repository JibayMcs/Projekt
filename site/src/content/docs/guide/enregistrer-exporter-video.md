---
title: Enregistrer et exporter une vidéo
description: "Enregistrer la sortie en direct avec le nœud Sortie fichier vidéo, ou exporter un projet hors ligne image par image avec le son du lecteur audio, vers MP4, WebM, ProRes ou une séquence PNG."
sidebar:
  order: 20
---

Projekt écrit des vidéos de deux façons.

| | Enregistrement en direct | Export hors ligne |
|---|---|---|
| Où | nœud **Sortie fichier vidéo** (`output.file`) | `projekt --export` ou **Fichier > Exporter la vidéo...** |
| Horloge | l'horloge murale, pendant le jeu | l'horloge du projet, image par image |
| Vitesse | temps réel (des images peuvent être perdues) | aussi vite que la machine le permet, sans perte |
| Son | la sortie système (ce que joue la machine) | le premier `audio.player` du projet, rendu hors ligne |
| Résultat | ce qui s'est passé, imprévus compris | déterministe : deux exports donnent les mêmes images |

## Les codecs

Chaque codec essaie une liste d'encodeurs ffmpeg : le premier qui s'ouvre gagne, les encodeurs matériels d'abord (NVENC chez NVIDIA, QSV chez Intel, AMF chez AMD sous Windows, VAAPI sous Linux), puis les logiciels libres.

| Codec | Conteneur |
|---|---|
| Automatique (`auto`) : H.264 matériel si possible | `.mp4` |
| H.264, HEVC, AV1 | `.mp4` |
| VP9 | `.webm` |
| ProRes 422, pour le montage | `.mov` |
| Séquence PNG | un dossier (`frame_000000.png`... et `audio.wav`), sans ffmpeg |

La commande `projekt --codecs` liste ce qui s'ouvre sur votre machine. Le son est en AAC (ou Opus pour le WebM), stéréo 48 kHz. Le débit par défaut est d'environ 12 Mbit/s en 1080p60 ; le paramètre `bitrate` (Mbit/s) le règle.

## Enregistrer en direct

1. Reliez votre image finale à l'entrée du nœud **Sortie fichier vidéo**.
2. Réglez `folder` (relatif au projet, `recordings` par défaut), `name`, `codec`, `fps` et, si besoin, `width` et `height` (0 : la taille de l'entrée).
3. Pour enregistrer le son joué par la machine, mettez `audio` sur « Sortie système ».
4. Cliquez sur **Enregistrer** dans le panneau, ou liez `recording` à un canal : un bouton MIDI, une note d'Ableton. Un second clic ferme le fichier.

Le fichier s'appelle `<nom>-AAAAMMJJ-HHMMSSZ.<extension>` (heure UTC). Le panneau affiche la durée, le nombre d'images et celles qui ont été **perdues** (rendu en retard, encodeur dépassé). Les `.mp4` et `.mov` sont écrits en fragments : si Projekt s'arrête brutalement, ce qui était écrit reste lisible.

## Exporter hors ligne

Depuis l'interface : **Fichier > Exporter la vidéo...** (fichier de sortie, durée, cadence, taille, début ou position, codec, débit), avec une barre de progression et un bouton Annuler. Le rendu en direct continue pendant l'export, et le projet exporté est celui qui est ouvert, enregistré ou non.

En ligne de commande :

```sh
projekt --export examples/v3/p2-showcase.projekt clip.mp4 --duration 10 --fps 30 --size 1920x1080
```

Options : `--start <s>` (début en secondes) ou `--position <temps>` (début en noires d'un transport Ableton simulé), `--codec`, `--bitrate`.

- **Image par image** : l'image `k` est calculée à l'instant `début + k / fps`, quel que soit le temps de calcul. Les 4K à 60 images par seconde sont donc possibles même si l'aperçu n'y arrive pas.
- **Son** : le premier **Lecteur audio** du projet qui a un fichier. Son analyse (graves, médiums, aigus, temps, mesures) est calculée pour l'instant exact de chaque image, et le son est mixé dans la vidéo. Les clés d'animation calées sur `position` suivent donc le lecteur, image par image.
- **Calage sur des temps** : `--position` simule un transport d'Ableton qui joue à 120 BPM à partir de ce temps, pour que les nœuds Ableton suivent aussi.
- **Déterministe** : deux exports du même projet donnent les mêmes images. Un export annulé ou en échec ne laisse pas de fichier partiel.

## Exemple : exporter le projet p2-showcase

```sh
projekt --export examples/v3/p2-showcase.projekt p2.mp4 --duration 2 --fps 30 --size 640x360
ffprobe p2.mp4
```

Le fichier fait 2 secondes, 60 images en 640 x 360 à 30 images par seconde, en H.264 avec une piste AAC : le texte 3D tourne au rythme des clés d'animation calées sur le lecteur audio, et la vidéo de flux optique avance avec l'horloge du projet.

Voir aussi [Sortie et performance](../sortie-performance/) et [Partager l'image](../partage-image/).
