---
title: Ce que permet le MCP
description: Ce que Claude peut faire dans Projekt, et pourquoi tout reste annulable.
sidebar:
  order: 1
---

Le **MCP** (Model Context Protocol) est un standard qui permet à un assistant d'utiliser des outils. Projekt en fournit une vingtaine (voir la [liste des outils](../outils-mcp/)). Le serveur est **intégré à l'application** : pas de programme à installer en plus, il démarre avec Projekt.

## Ce que Claude peut faire

- **Lire** votre graphe : les nœuds, leurs paramètres, leurs liens, les erreurs.
- **Modifier** le graphe : ajouter, relier, régler, renommer, ranger, regrouper des nœuds.
- **Écrire des shaders** (WGSL ou GLSL) et récupérer l'erreur de compilation éventuelle.
- **Créer une scène 3D** type en une demande.
- **Brancher la musique** : lier des paramètres aux canaux de l'analyse audio ou d'Ableton, lire les valeurs en direct.
- **Regarder le résultat** : capture d'un nœud ou de la sortie, à l'instant présent ou à un instant précis.
- **Mesurer** le coût de chaque nœud sur le GPU.
- **Enregistrer** ou **ouvrir** un projet, ouvrir un exemple.

## Claude modifie le graphe que vous avez sous les yeux

Claude travaille sur le **graphe ouvert dans votre fenêtre**, pas sur une copie. Ses modifications apparaissent dans l'éditeur dès l'image suivante.

## Tout s'annule

- **Ctrl+Z** dans Projekt annule la dernière modification de Claude, comme un geste de votre part.
- Un **lot** de modifications (`apply_commands`, `set_params`) est **une seule étape** : un Ctrl+Z défait tout le lot.
- Un lot invalide n'est pas appliqué du tout : tout ou rien.
- Claude peut annuler **ses propres** modifications avec `undo`. Il refuse d'annuler un geste que vous avez fait vous-même, sauf si vous le lui demandez expressément.
- L'enregistrement automatique n'écrit que la copie de session : votre fichier `.projekt` n'est modifié que par **Ctrl+S** ou si vous demandez à Claude d'enregistrer.

## Sécurité

Le serveur n'écoute que sur votre machine (`127.0.0.1`) et refuse les requêtes dont l'en-tête `Host` ou `Origin` n'est pas local. Rien n'est ouvert sur le réseau, il n'y a rien à régler dans le pare-feu.

## Réglages du serveur

| Réglage | Effet |
| --- | --- |
| `projekt --sans-mcp [projet]` | ne démarre pas le serveur pour cette session |
| variable `PROJEKT_MCP=0` (ou `false`, `off`, `non`) | ne démarre pas le serveur |
| variable `PROJEKT_MCP_PORT=5000` | écoute sur un autre port (47811 par défaut) |

Si le port est déjà pris (une autre instance de Projekt par exemple), Projekt ne plante pas : la barre d'état indique le port et comment le changer, et l'éditeur fonctionne normalement.
