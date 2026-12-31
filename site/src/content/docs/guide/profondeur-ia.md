---
title: Profondeur par IA
description: "Estimer la profondeur relative d'une caméra, d'une vidéo ou d'une image avec un modèle téléchargé à la demande, en direct ou hors ligne."
sidebar:
  order: 34
  hidden: true
---

Projekt estime la profondeur d'une image avec un réseau de neurones (Depth Anything V2 Small). C'est une **profondeur relative**, pas des mètres : par défaut, proche est noir et loin est blanc. Elle ne remplace pas un capteur de profondeur, et elle n'est pas juste contre une mesure réelle.

## Le modèle se télécharge à la demande

Il n'est **pas livré** avec Projekt (environ 70 à 85 Mo avec ses bibliothèques, selon le système). La première fois, une fenêtre liste les fichiers, leur taille, leur provenance et leur licence, et rien n'est téléchargé avant votre accord. Chaque fichier est vérifié (SHA-256). Ensuite le calcul marche sans réseau. **Utiliser des fichiers locaux...** installe depuis un dossier, sans réseau.

![La fenêtre d'accord du téléchargement](../../../assets/guide/profondeur-accord.png)

## En direct : le nœud Profondeur par IA

Le nœud **Profondeur par IA** (`texture.depth_estimate`) prend une texture (caméra, vidéo, NDI) et sort la carte de profondeur. **Installer le modèle...** apparaît dans ses réglages tant qu'il manque.

| Paramètre | Ce qu'il fait |
|---|---|
| **Résolution d'analyse** | 252 px (rapide), 378 px (conseillée), 518 px (fine et lente) |
| **Lissage dans le temps** | moins de scintillement, mais des traînées sur les mouvements rapides |
| **Inversion (proche en blanc)** | à activer pour Relief 3D et Lidar |
| **Cadence maximale en direct** | 15 par seconde par défaut, 30 au plus |
| **Calculer avec** | carte graphique, ou processeur (beaucoup plus lent) |

Le rendu n'attend jamais le modèle : il garde la dernière profondeur prête. **Cadence mesurée** (30 décembre 2026, portable avec GPU RTX 4070, vidéo 1920x1080 analysée en 672x378) : **11 à 13 profondeurs par seconde**, avec 56 à 116 ms de retard. 60 par seconde n'est pas possible. Votre matériel donnera d'autres valeurs ; le nœud affiche la sienne. À l'export, chaque image a sa profondeur.

## Hors ligne : calculer la profondeur d'un fichier

Sous le fichier d'un nœud **Vidéo** ou **Image**, **Calculer la profondeur** écrit une vidéo ProRes `.mov` de même durée, ou une image `.exr` ou `.png`, puis peut ajouter le lecteur. En ligne de commande : `projekt --depth entrée --output sortie`.

## Limites

- Linux et Windows sur processeur x86 64 bits seulement. Le calcul n'a pas été essayé sur un vrai Windows.
- Sous Windows, les bibliothèques demandent le runtime Visual C++ x64 de Microsoft.
