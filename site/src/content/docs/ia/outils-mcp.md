---
title: Liste des outils MCP
description: Tous les outils que Projekt met à disposition de Claude.
sidebar:
  order: 6
---

Les noms des outils sont en anglais, leurs descriptions en français. Un nœud se désigne par son **identifiant** (un nombre, visible avec `get_graph`). Les ports se notent `identifiant.port`, par exemple `12.sortie`.

## Lire

| Outil | Rôle |
| --- | --- |
| `describe_capabilities` | liste les types de nœuds (ports, paramètres, plages, catégories) et le format des commandes |
| `describe_node` | décrit un nœud : paramètres (valeur, défaut, bornes, unité, choix, modulation), entrées, sorties, erreur, canaux courants |
| `get_graph` | renvoie le graphe courant et le composant ouvert dans l'éditeur |
| `get_errors` | liste les erreurs par nœud (shader invalide, fichier introuvable...) |
| `get_canaux` | valeurs courantes des canaux des nœuds Canaux (analyse audio, LFO...) |
| `get_ableton` | état d'Ableton Live reçu par Projekt Link : tempo, lecture, position, slots, macros, niveaux |
| `get_performance` | coût GPU de l'image et de chaque nœud, cadence réelle de la sortie |

## Modifier

| Outil | Rôle |
| --- | --- |
| `apply_commands` | lot atomique de commandes : ajouter, supprimer, relier, délier, régler, lier une modulation, déplacer, renommer, grouper, exposer... Tout ou rien |
| `set_params` | règle plusieurs paramètres de plusieurs nœuds en une seule étape d'annulation |
| `connect` | relie une sortie à une entrée (`de` et `vers`) |
| `disconnect` | supprime un lien |
| `group_nodes` | regroupe des nœuds dans un composant |
| `ungroup` | dégroupe un composant |
| `expose_param` | expose le paramètre d'un nœud contenu sur son composant |
| `arrange_nodes` | range les nœuds de gauche à droite selon le flux |
| `create_shader` | crée un nœud shader (WGSL ou GLSL) avec son code, renvoie l'erreur de compilation éventuelle |
| `create_scene_3d` | crée d'un coup une scène 3D type (rendu, caméra, lumière, objets avec matériau) |

## Regarder

| Outil | Rôle |
| --- | --- |
| `snapshot` | image PNG d'un nœud ou de la sortie, à l'instant présent (`taille_max` : 512 par défaut) |
| `snapshot_at` | image PNG à un instant donné (`temps` en secondes ou `position` en noires Ableton), sans changer ce que vous voyez |
| `set_preview_mode` | règle le mode d'aperçu des nœuds (`tous`, `sortie`, `survol`, `fige`) et la pause de l'animation |

## Musique

| Outil | Rôle |
| --- | --- |
| `transport` | lecture, pause ou `aller_a` (position en secondes) d'un Lecteur audio |

## Annuler

| Outil | Rôle |
| --- | --- |
| `undo` | annule la dernière modification faite par le MCP (refuse un geste de l'utilisateur, sauf `force`) |
| `redo` | rétablit la dernière modification annulée |

## Projets

| Outil | Rôle |
| --- | --- |
| `save_project` | enregistre le projet ouvert (`chemin` en `.projekt` optionnel, `ecraser` pour remplacer un autre fichier) |
| `open_project` | ouvre un fichier `.projekt` (refusé si le projet courant a des modifications non enregistrées) |
| `list_examples` | liste les projets d'exemple |
| `open_example` | ouvre un exemple de la liste |

## Les commandes d'`apply_commands`

Chaque commande est un objet avec un champ `op`. Un nœud se désigne par son identifiant ou par la `ref` d'un `ajouter_noeud` placé plus haut dans le même lot : on peut créer et relier en un seul appel.

| `op` | Effet |
| --- | --- |
| `ajouter_noeud` | ajoute un nœud (`kind`, `ref`, `params`, `position`, `nom`) |
| `supprimer_noeud` | supprime un nœud |
| `relier` / `delier` | relie ou délie une sortie et une entrée |
| `regler_parametre` | règle un paramètre (nombre, booléen, texte ou tableau de 2, 3 ou 4 nombres) |
| `lier_modulation` | lie un paramètre à un canal (`source`, `canal`, `echelle`, `decalage`, `plage`) |
| `delier_modulation` | enlève la modulation d'un paramètre |
| `deplacer_noeud` / `renommer_noeud` | déplace ou renomme |
| `grouper` / `degrouper` | regroupe ou dégroupe en composant |
| `exposer_parametre` / `masquer_parametre` | expose ou masque un paramètre sur un composant |

Exemple :

```json
{
  "commandes": [
    {"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c", "params": {"couleur": [1, 0, 0.2, 1]}},
    {"op": "ajouter_noeud", "kind": "sortie.ecran", "ref": "s", "position": [240, 0]},
    {"op": "relier", "de": {"noeud": "c", "port": "sortie"}, "vers": {"noeud": "s", "port": "entree"}}
  ]
}
```

En cas de succès, la réponse donne `applique: true` et les identifiants créés. En cas d'erreur, rien n'est appliqué et chaque erreur est listée avec sa commande.
