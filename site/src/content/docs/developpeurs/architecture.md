---
title: Architecture
description: Les crates de Projekt, leur rôle et le trajet d'une modification.
---

Projekt est un dépôt Cargo (workspace) : une application d'interface, un modèle de graphe et un
moteur de rendu, auxquels s'ajoutent un serveur MCP, la réception d'Ableton Live et la vidéo.

| Crate | Rôle |
| --- | --- |
| `projekt-app` | Application et binaire `projekt` : interface egui, ligne de commande, serveur MCP intégré. |
| `projekt-graph` | Modèle du graphe de nœuds, sans GPU : nœuds, liens, paramètres, composants, historique annulable, registre des types. |
| `projekt-engine` | Évaluation du graphe et rendu wgpu : un opérateur par nœud. |
| `projekt-mcp` | Serveur MCP (HTTP streamable local) : outils de lecture et de modification du graphe. |
| `projekt-link` | Réception OSC du plugin Projekt Link et état Ableton partagé (notes, macros, niveau, transport). |
| `projekt-audio` | Capture d'une entrée audio et analyse hors rendu : bandes basses, médiums, aigus, niveau, attaques. |
| `projekt-video` | Décodage vidéo (types toujours présents, décodeur ffmpeg derrière la fonctionnalité `ffmpeg`). |

Le plugin Projekt Link (`plugins/projekt-link`) est une bibliothèque séparée, qui se compile
aussi en VST3 pour Ableton Live.

## Le trajet d'une modification

1. Une action vient de l'interface, ou d'un outil MCP. Le serveur MCP ne touche jamais le graphe :
   il envoie une requête sur un canal, que l'application traite sur son propre fil.
2. Toute modification passe par `History` (`projekt-graph`) : elle est annulable, et un lot de
   commandes s'applique d'un seul tenant.
3. Le moteur (`projekt-engine`) recalcule les nœuds dont les entrées, les paramètres ou la
   résolution ont changé, dans l'ordre du graphe. Chaque nœud rend une texture, une valeur, des
   canaux ou une géométrie selon son type.
4. L'interface affiche la sortie et l'état de chaque nœud (erreurs, avertissements).

## Où sont les types de nœuds

Un type de nœud est une définition (`crates/projekt-graph/src/noeuds/`) et un opérateur
(`crates/projekt-engine/src/operateurs/`). Les deux sont découverts à la compilation, sans liste
centrale : voir [Ajouter un nœud](../ajouter-un-noeud/).

## Ports réseau

- `47810` : réception du plugin Projekt Link (OSC).
- `47811` : serveur MCP intégré, à l'écoute sur `127.0.0.1`. `--sans-mcp` ou `PROJEKT_MCP=0`
  le désactivent ; `PROJEKT_MCP_PORT` change le port.

Les essais automatisés utilisent d'autres ports (voir [Essais](../essais/)).
