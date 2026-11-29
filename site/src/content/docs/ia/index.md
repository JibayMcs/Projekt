---
title: Claude et MCP
description: Piloter Projekt avec Claude grâce au serveur MCP intégré.
sidebar:
  order: 0
---

Projekt contient un **serveur MCP** : un assistant comme Claude peut voir le graphe ouvert dans votre fenêtre, ajouter des nœuds, écrire des shaders, lier des paramètres à la musique, regarder le résultat par des captures et annuler ses modifications. Vous décrivez ce que vous voulez en français, Claude agit dans votre projet.

## Les pages de cette section

| Page | Contenu |
| --- | --- |
| [Ce que permet le MCP](./ce-que-permet-le-mcp/) | ce que Claude peut faire, et comment tout reste annulable |
| [Installer avec Claude Desktop](./claude-desktop/) | Node.js, mcp-remote, script PowerShell, configuration manuelle |
| [Installer avec Claude Code](./claude-code/) | une commande ou un fichier `.mcp.json` |
| [La skill projekt-vj](./skill-projekt-vj/) | apprendre à Claude à bien travailler avec Projekt |
| [Exemples et bonnes pratiques](./exemples-et-bonnes-pratiques/) | quoi demander, comment vérifier, comment annuler |
| [Liste des outils MCP](./outils-mcp/) | tous les outils, un par un |

## En deux minutes

1. Lancez **Projekt** : le serveur démarre avec lui, à l'adresse `http://127.0.0.1:47811/mcp`, uniquement sur votre machine.
2. Branchez Claude : [Claude Desktop](./claude-desktop/) ou [Claude Code](./claude-code/).
3. Demandez par exemple : « Décris le graphe ouvert dans Projekt, puis fais une capture de la sortie. »
4. Si une modification ne vous plaît pas : **Ctrl+Z** dans Projekt.
