---
title: Liste des outils MCP
description: Tous les outils que Projekt met à disposition de Claude.
sidebar:
  order: 6
---

Les noms des outils sont en anglais, leurs descriptions en français. Un nœud se désigne par son **identifiant** (un nombre, visible avec `get_graph`). Les ports se notent `identifiant.port`, par exemple `12.output`.

## Lire

| Outil | Rôle |
| --- | --- |
| `describe_capabilities` | liste les types de nœuds (ports, paramètres, plages, catégories) et le format des commandes |
| `describe_node` | décrit un nœud : paramètres (valeur, défaut, bornes, unité, choix, modulation), entrées, sorties, erreur, canaux courants |
| `get_graph` | renvoie le graphe courant et le composant ouvert dans l'éditeur |
| `get_errors` | liste les erreurs par nœud (shader invalide, fichier introuvable...) |
| `get_channels` | valeurs courantes des canaux des nœuds Canaux (analyse audio, LFO...) |
| `get_ableton` | état d'Ableton Live reçu par Projekt Link : tempo, lecture, position, slots, macros, niveaux |
| `get_performance` | coût CPU et GPU de l'image et de chaque nœud, cadence réelle de la sortie, mémoire graphique estimée ([détail](#mesurer-les-performances)) |

### Mesurer les performances

`get_performance` renvoie, sans aucune variable d'environnement :

- `cpu.evaluation_ms` : temps CPU du calcul du graphe par image, en moyenne (`avg`) et au pire (`max`) ;
- `cpu.frame_ms` : temps CPU de l'image complète, interface comprise ;
- `cpu.nodes` : le coût CPU de chaque nœud, avec `avg_ms` (par image), `max_ms` et `recomputed` (nombre d'images qui l'ont recalculé) ;
- `nodes` et `gpu_frame_ms` : le coût GPU, si la carte graphique sait le mesurer ;
- `gpu_memory` : la mémoire graphique estimée.

Les temps CPU portent sur les 120 dernières images (2 secondes à 60 i/s). Le budget d'une image à 60 i/s est de 16,7 ms. Quand la fenêtre de Projekt est réduite et qu'aucune sortie n'est visible, seuls les calculs demandés par les outils sont comptés. Les mêmes chiffres sont dans le panneau **Vue > Panneau Performance**.

## Modifier

| Outil | Rôle |
| --- | --- |
| `apply_commands` | lot atomique de commandes : ajouter, supprimer, relier, délier, régler, lier une modulation, déplacer, renommer, grouper, exposer... Tout ou rien |
| `set_params` | règle plusieurs paramètres de plusieurs nœuds en une seule étape d'annulation |
| `connect` | relie une sortie à une entrée (`from` et `to`) |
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
| `snapshot` | image PNG d'un nœud ou de la sortie, à l'instant présent (`max_size` : 512 par défaut) |
| `snapshot_at` | image PNG à un instant donné (`time` en secondes ou `position` en noires Ableton), sans changer ce que vous voyez ; `bpm`, `link_slots` (stems ou valeurs par slot) et `warmup` [simulent Ableton et rejouent l'état](../../guide/enregistrer-exporter-video/#simuler-ableton-et-rejouer-létat) |
| `set_preview_mode` | règle le mode d'aperçu des nœuds (`all`, `output`, `hover`, `frozen`) et la pause de l'animation |

## Musique

| Outil | Rôle |
| --- | --- |
| `transport` | `play`, `pause` ou `seek` (position en secondes) d'un Lecteur audio |
| `subtitles` | lit ou recale les phrases d'un nœud Sous-titres (`texture.subtitles`) : `edits` (index, début, fin, texte) et `shift` réécrivent le fichier `.srt` ou `.lrc` avec une sauvegarde `.bak` |

## Annuler

| Outil | Rôle |
| --- | --- |
| `undo` | annule la dernière modification faite par le MCP (refuse un geste de l'utilisateur, sauf `force`) |
| `redo` | rétablit la dernière modification annulée |

## Projets

| Outil | Rôle |
| --- | --- |
| `save_project` | enregistre le projet ouvert (`path` en `.projekt` optionnel, `overwrite` pour remplacer un autre fichier) |
| `open_project` | ouvre un fichier `.projekt` (refusé si le projet courant a des modifications non enregistrées) |
| `list_examples` | liste les projets d'exemple |
| `open_example` | ouvre un exemple de la liste |

## Les commandes d'`apply_commands`

Chaque commande est un objet avec un champ `op`. Un nœud se désigne par son identifiant ou par la `ref` d'un `add_node` placé plus haut dans le même lot : on peut créer et relier en un seul appel.

| `op` | Effet |
| --- | --- |
| `add_node` | ajoute un nœud (`kind`, `ref`, `params`, `position`, `name`) |
| `remove_node` | supprime un nœud |
| `connect` / `disconnect` | relie ou délie une sortie et une entrée |
| `set_param` | règle un paramètre (nombre, booléen, texte ou tableau de 2, 3 ou 4 nombres) |
| `bind_modulation` | lie un paramètre à un canal (`source`, `channel`, `scale`, `offset`, `range`) |
| `unbind_modulation` | enlève la modulation d'un paramètre |
| `move_node` / `rename_node` | déplace ou renomme |
| `group` / `ungroup` | regroupe ou dégroupe en composant |
| `expose_param` / `hide_param` | expose ou masque un paramètre sur un composant |

Exemple :

```json
{
  "commands": [
    {"op": "add_node", "kind": "texture.color", "ref": "c", "params": {"color": [1, 0, 0.2, 1]}},
    {"op": "add_node", "kind": "output.screen", "ref": "s", "position": [240, 0]},
    {"op": "connect", "from": {"node": "c", "port": "output"}, "to": {"node": "s", "port": "input"}}
  ]
}
```

En cas de succès, la réponse donne `applied: true` et les identifiants créés. En cas d'erreur, rien n'est appliqué et chaque erreur est listée avec sa commande.
