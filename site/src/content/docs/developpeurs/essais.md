---
title: Essais
description: Lancer les vérifications de Projekt, les rendus sans fenêtre et le banc d'essai de l'éditeur.
---

## La gate Rust

```sh
sh scripts/check-rust.sh
```

Ce script compile le workspace (`cargo build --workspace --all-targets`), lance tous les tests
(`cargo test --workspace`), puis ceux du plugin Projekt Link (`scripts/test-plugin.sh`). Il doit
passer avant tout commit.

Les tests qui ont besoin d'un GPU échouent s'il n'y en a pas. Sur une machine sans GPU, définissez
`PROJEKT_SANS_GPU=1` : ces tests sont alors sautés, en le signalant.

## Rendre un projet sans fenêtre

```sh
projekt --snapshot examples/v3/soleil.projekt rendu.png
projekt --snapshot examples/v3/pendules-ableton.projekt rendu.png --snapshot-position 16
```

`--snapshot` rend la sortie d'un projet dans un PNG, sans ouvrir de fenêtre, puis quitte.
`--snapshot-position` fixe le transport Ableton simulé à une position, en noires. Le rendu est
alors déterministe. `--catalogue-json [fichier]` écrit le catalogue des types de nœuds, sans
fenêtre ni GPU.

## Le banc d'essai de l'éditeur

`scripts/essai-gui.sh` lance Projekt sous un serveur X privé (Xvfb), joue un scénario avec
xdotool et enregistre une capture PNG après chaque étape :

```sh
sh scripts/essai-gui.sh scripts/essai-gui/zoom.essai
```

Il sert à vérifier l'éditeur de nœuds sans toucher à l'écran de l'utilisateur ni à sa session.
La fenêtre s'ouvre sur un serveur X distinct de la session courante. Le scénario travaille sur une
copie du projet, dans un dossier temporaire, et l'enregistrement automatique y écrit aussi. Le
script se termine par 0 si toutes les vérifications passent, 1 sinon, et 2 si l'environnement ou
le scénario est incorrect.

Prérequis : `xvfb-run`, `xdotool` (paquets `xvfb` et `xdotool`), `import` (ImageMagick) et
`python3`, plus le binaire `cargo build --release -p projekt-app`.

Chaque action d'un scénario est une ligne : `clic-noeud <nom>`, `zoom-vers <zoom> <x> <y>`,
`verifier-noeud <nom>`, `touche <combinaison>`, etc. Le détail des actions et des variables est
dans `docs/essai-gui.md` du dépôt.

## Ports réseau pendant les essais

Le banc d'essai fixe `PROJEKT_MCP_PORT=47921` et `PROJEKT_LINK_PORT=47920` pour la Projekt lancée.
Les ports 47810 (Projekt Link) et 47811 (MCP) de la session de travail ne doivent jamais servir à
un essai : vérifiez qu'aucune instance de Projekt ne tourne déjà avant de lancer une suite.
