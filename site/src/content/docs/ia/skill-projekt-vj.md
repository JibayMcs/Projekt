---
title: La skill projekt-vj
description: "Une skill qui apprend à Claude à travailler avec Projekt : méthode, shaders, canaux audio et Ableton."
sidebar:
  order: 4
---

Une **skill** est un petit guide que Claude consulte quand il en a besoin. La skill **`projekt-vj`** lui apprend à bien piloter Projekt : dans quel ordre utiliser les outils, comment écrire un shader, quels canaux audio existent, comment vérifier par capture.

Elle se déclenche dès que vous parlez de Projekt, d'un fichier `.projekt`, de visuels, d'un clip ou de VJing.

## Ce qu'elle lui apprend

- **La méthode** : lire avant d'agir (`get_graph`, `describe_node`, `get_channels`), modifier par lots (`apply_commands`, `set_params`), vérifier (`get_errors` puis `snapshot`), annuler proprement (`undo`), enregistrer seulement sur demande.
- **Les commandes** d'`apply_commands` : ajouter, relier, régler, lier une modulation...
- **Les shaders WGSL** : la fonction `image(uv, t)`, les paramètres `p1` à `p8`, les couleurs `c1` et `c2`, les entrées `a` et `b`.
- **Les canaux** de l'analyse audio, du lecteur audio et d'Ableton, dont le choix de la source (sortie système, carte son externe, fichier).
- **La rétroaction** (traînées, échos) et la performance.
- **Le style de travail** : répondre en français, annoncer ce qui change, faire un lot, montrer la capture, ne jamais supprimer vos nœuds sans le dire.

## Installer la skill dans Claude Desktop

1. Repérez l'archive **`projekt-vj.zip`** dans le dossier `Claude` du paquet Windows (le dossier `skills/projekt-vj` contient la même skill, dépliée).
2. Dans Claude Desktop : **Paramètres, Capacités** (ou « Skills »).
3. Choisissez **Importer une skill** et sélectionnez `projekt-vj.zip`.
4. Vérifiez que les skills sont activées dans les paramètres (l'exécution de code doit être activée).

## Avec Claude Code

Copiez le dossier `projekt-vj` (celui qui contient `SKILL.md`) dans le dossier `skills` de votre configuration Claude Code, ou dans `.claude/skills` du dossier où vous travaillez.

## Donner le contexte d'un projet

La skill est générale. Pour un clip précis, ajoutez un fichier d'explications : rôle de chaque nœud, intentions artistiques, règles à respecter. Le clip d'exemple Deus Ex Solaris en fournit un, `CLAUDE.md`, qui décrit le graphe nœud par nœud, les paramètres du shader principal et la structure du morceau.

- **Claude Code** lit ce fichier automatiquement quand vous ouvrez le dossier.
- **Claude Desktop** : créez un **Projet** et collez le contenu du fichier dans ses **instructions**.

Un bon fichier de contexte contient : ce que fait chaque nœud important (avec son numéro), quels canaux pilotent quels paramètres, ce qu'il ne faut pas toucher, et comment vérifier un changement.
