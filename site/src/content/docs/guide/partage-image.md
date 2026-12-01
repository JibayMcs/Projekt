---
title: "Partager l'image : NDI, Spout, v4l2loopback"
description: "Envoyer l'image de Projekt vers Resolume, OBS, TouchDesigner ou une visio, et en recevoir : nœuds NDI, Spout (Windows) et webcam virtuelle v4l2loopback (Linux)."
sidebar:
  order: 19
---

Projekt échange des images en direct avec d'autres logiciels par trois voies.

| Nœud | Rôle | Système |
|---|---|---|
| **Sortie NDI** (`output.ndi`) | envoie une texture comme source NDI sur le réseau | Linux, Windows |
| **Entrée NDI** (`texture.ndi`) | reçoit une source NDI | Linux, Windows |
| **Sortie Spout** (`output.spout`) | publie une texture comme émetteur Spout | Windows |
| **Entrée Spout** (`texture.spout`) | reçoit un émetteur Spout de la machine | Windows |
| **Sortie webcam virtuelle** (`output.v4l2loopback`) | écrit l'image dans `/dev/videoN` | Linux |

Le rendu n'attend jamais l'envoi : les sorties lisent leur texture en différé et confient les pixels à un fil dédié. Elles envoient à chaque image, affichées ou non. Réglages communs des sorties : `active`, `width` et `height` (0 : la taille de l'entrée), `fps` (1 à 240). Les entrées ont `source` (vide : la première trouvée), `active`, `fit`, et les canaux `fps` et `connected`.

## NDI

Projekt n'embarque pas NDI : il charge le runtime NDI s'il est installé (NDI 5 ou plus récent). Sans lui, tout fonctionne et les nœuds NDI affichent « Runtime NDI introuvable ». Installez [NDI Tools](https://ndi.video/tools/) sous Windows, le SDK ou le paquet `libndi` de votre distribution sous Linux, puis relancez Projekt. La variable `PROJEKT_NDI_LIBRARY` peut désigner directement la bibliothèque.

- La sortie publie la source sous le nom `name` (« Projekt »). Les autres machines la voient sous la forme `MACHINE (Projekt)`. La transparence est transmise.
- L'entrée liste les sources découvertes sur le réseau. Une source absente reste choisie, marquée « (indisponible) », et la réception reprend à son retour.
- Les machines doivent être sur le même réseau, avec la découverte mDNS autorisée par le pare-feu (UDP 5353, TCP 5960 et suivants).

Côté autres logiciels : dans **Resolume**, la source apparaît sous Sources > NDI ; dans **OBS**, le plugin DistroAV ajoute une « NDI Source » ; dans **TouchDesigner**, un `NDI In TOP` la reçoit.

## Spout (Windows)

Spout partage des textures entre applications d'une même machine. Projekt passe par la mémoire du processeur : quelques millisecondes d'aller-retour en 1080p, plus en 4K, d'où l'intérêt de limiter `width` et `height`. Si le nom est déjà pris, Projekt ajoute un suffixe (`Projekt_2`). En entrée, seuls les formats 8 bits sont lus. Resolume, OBS (plugin Spout2) et TouchDesigner le reconnaissent. Sous Linux, les nœuds existent mais l'indiquent : utilisez NDI.

## Webcam virtuelle (Linux)

`output.v4l2loopback` fait de Projekt une webcam pour OBS, un navigateur ou une visio. Chargez d'abord le module du noyau :

```sh
sudo apt install v4l2loopback-dkms
sudo modprobe v4l2loopback devices=1 video_nr=10 card_label=Projekt exclusive_caps=1
```

`video_nr=10` crée `/dev/video10`, `card_label` est le nom vu par les applications, et `exclusive_caps=1` est nécessaire pour Chrome, Firefox et la plupart des visios. Votre compte doit appartenir au groupe `video`. Pour charger le module à chaque démarrage, déclarez-le dans `/etc/modules-load.d/` et `/etc/modprobe.d/`. Réglez ensuite `device` sur `/dev/video10` (vide : le premier périphérique v4l2loopback). La taille par défaut est 1280 x 720 à 30 images par seconde.

## Exemple : Projekt dans Resolume et dans une visio

1. Branchez la sortie de votre scène sur une **Sortie NDI** nommée « Projekt » ; dans Resolume, ajoutez la source NDI : c'est un calque comme un autre.
2. Sur la même scène, branchez une **Sortie webcam virtuelle** (Linux) : choisissez « Projekt » comme caméra dans la visio.
3. En sens inverse, une **Entrée NDI** ramène dans Projekt la sortie d'un autre logiciel, à traiter avec n'importe quel effet.

Voir aussi [Caméra et carte HDMI](../camera-et-carte-hdmi/) et [Sortie et performance](../sortie-performance/).
