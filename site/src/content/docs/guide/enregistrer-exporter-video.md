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
2. Réglez `folder` (relatif au projet, `recordings` par défaut), `name`, `codec`, `fps` et, si besoin, `width` et `height` (0 : la taille de l'entrée). Le bouton **Parcourir…** à côté de `folder` choisit le dossier sur votre disque.
3. Pour enregistrer le son joué par la machine, mettez `audio` sur « Sortie système ».
4. Cliquez sur **Enregistrer** dans le panneau, ou liez `recording` à un canal : un bouton MIDI, une note d'Ableton. Un second clic ferme le fichier.

Le fichier s'appelle `<nom>-AAAAMMJJ-HHMMSSZ.<extension>` (heure UTC). Si ce nom est déjà pris, Projekt ajoute `-2`, `-3`... : un enregistrement n'écrase jamais un fichier. Le panneau affiche la durée, le nombre d'images et celles qui ont été **perdues** (rendu en retard, encodeur dépassé).

### Finalisation

À l'arrêt, le panneau affiche « Finalisation » pendant que le fichier se ferme ; le rendu continue. « Enregistré » n'apparaît qu'une fois le fichier complet. En cas d'échec, le message « Enregistrement incomplet » donne le fichier et la raison. Attendez « Enregistré » avant de copier ou de monter la vidéo.

Si vous quittez Projekt pendant un enregistrement, il ferme les fichiers et les attend (10 secondes au plus). Un fichier non terminé à temps est signalé au démarrage suivant.

Les `.mp4` et `.mov` sont écrits en fragments : si Projekt s'arrête brutalement, ce qui était écrit reste lisible. Cette garantie ne vaut pas pour le `.webm`.

## Exporter hors ligne

Depuis l'interface : **Fichier > Exporter la vidéo...** (fichier de sortie, avec **Parcourir…**, durée, cadence, taille, début ou position, codec, débit), avec une barre de progression et un bouton Annuler. Le rendu en direct continue pendant l'export, et le projet exporté est celui qui est ouvert, enregistré ou non.

En ligne de commande :

```sh
projekt --export mon-clip.projekt clip.mp4 --duration 10 --fps 30 --size 1920x1080
```

Options : `--start <s>` (début en secondes) ou `--position <temps>` (début en noires d'un transport Ableton simulé), `--bpm`, `--link-slot`, `--warmup` (voir [plus bas](#simuler-ableton-et-rejouer-létat)), `--codec`, `--bitrate`.

- **Image par image** : l'image `k` est calculée à l'instant `début + k / fps`, quel que soit le temps de calcul. Les 4K à 60 images par seconde sont donc possibles même si l'aperçu n'y arrive pas.
- **Lecteurs audio** : tous ceux qui ont un fichier tournent dès la première image, chacun à la position de départ de l'export.
- **Son** : le premier **Lecteur audio** du projet qui a un fichier. Son analyse (graves, médiums, aigus, temps, mesures) est calculée pour l'instant exact de chaque image, et le son est mixé dans la vidéo. Les clés d'animation calées sur `position` suivent donc le lecteur, image par image.
- **Calage sur des temps** : `--position` simule un transport d'Ableton qui joue à partir de ce temps, au tempo de la scène, pour que les nœuds Ableton suivent aussi.
- **Déterministe** : deux exports du même projet donnent les mêmes images.

### Fichiers existants, annulation et finalisation

L'export s'écrit dans un fichier ou un dossier temporaire à côté de la destination (`<nom>.partial-…`), mis à sa place seulement une fois complet.

- **Vidéo déjà présente** : la fenêtre demande avant de la remplacer. L'ancienne reste intacte jusqu'à la fin du nouvel export. En ligne de commande, `--export` remplace sans demander.
- **Dossier contenant déjà une séquence PNG** : depuis la fenêtre, la nouvelle séquence va dans un nouveau dossier (`<dossier>-2`, puis `-3`...), annoncé avant de lancer ; l'ancienne n'est pas modifiée. Avec `--export`, elle va dans le dossier demandé et remplace les images de même nom. S'il reste des images d'une ancienne séquence plus longue, un avertissement donne leur nombre.
- **Annulation ou échec** : seul le temporaire est supprimé, les fichiers existants ne changent pas. Quitter Projekt annule aussi l'export en cours. Fermer la seule fenêtre d'export ne l'arrête pas.
- **Mise en place impossible** (disque, droits, fichier ouvert ailleurs) : le résultat est conservé et le message donne son chemin.

## Simuler Ableton et rejouer l'état

Sans Live, un export ou une capture (`projekt --snapshot`) peut simuler ce qu'une session fournit. Ces trois options sont les mêmes pour les deux, et Claude les a aussi dans l'outil `snapshot_at`.

```sh
projekt --snapshot clip.projekt image.png --snapshot-position 244.5 \
        --link-slot 5=stems/LOWs.wav --warmup 8
```

### Le tempo : `--bpm`

Sans cette option, Projekt prend le tempo écrit dans la scène (Lecteur audio, clés d'animation, horloge, motif...), et 120 si la scène n'en dit rien ou si les nœuds ne sont pas d'accord.

### Les slots Projekt Link : `--link-slot`

`--link-slot 5=stems/LOWs.wav` fait comme si un plugin **Projekt Link FX** jouait ce fichier sur le slot 5 : les nœuds d'analyse audio en source Ableton et le niveau Ableton reçoivent les mêmes canaux, aux mêmes échelles qu'en direct. Le stem doit commencer au début du morceau. Répétez l'option pour chaque slot.

Vous pouvez aussi donner des valeurs à la main : une constante, ou des clés `[secondes, valeur]`.

```sh
--link-slot '1={"level":0.5,"bass_attack":[[10,0],[10.1,1],[10.4,0]]}'
```

Les notes MIDI ne sont pas simulées.

### Rejouer l'état : `--warmup`

Les particules, la rétroaction, les lissages et les ressorts dépendent des images précédentes. `--warmup 8` calcule d'abord les 8 secondes qui précèdent, sans les écrire, pour que l'image ait le même aspect qu'au milieu de la lecture.

- Pour une capture, le warmup vaut 4 secondes par défaut quand la scène contient de tels nœuds (`--warmup 0` pour l'éviter).
- **Changement depuis 0.9.0** : une commande `--snapshot` existante sur une scène à état ne donne plus la même image, et prend plus de temps, sans aucune option ajoutée. Pour retrouver l'ancien rendu, ajoutez `--warmup 0`.
- Pour un export, il vaut 0 par défaut.
- Il coûte un calcul de la scène par image rejouée (30 par seconde pour une capture) : de l'ordre d'une demi-seconde de plus pour 4 secondes sur une scène en 1080p avec une bonne carte graphique.

## Exemple : un export court pour vérifier

```sh
projekt --export examples/v3/demo.projekt demo.mp4 --duration 2 --fps 30 --size 640x360
ffprobe demo.mp4
```

Le fichier fait 2 secondes, 60 images en 640 x 360 à 30 images par seconde, en H.264. Si votre projet contient un Lecteur audio avec un fichier, la vidéo a aussi une piste AAC, et les clés d'animation calées sur le lecteur le suivent image par image.

Voir aussi [Sortie et performance](../sortie-performance/) et [Partager l'image](../partage-image/).
