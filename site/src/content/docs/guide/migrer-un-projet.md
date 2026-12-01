---
title: Migrer un ancien projet
description: Convertir un fichier .projekt de la version 0.3 vers le nouveau format de la version 0.4, avec le script migrate-projekt.py.
sidebar:
  order: 11
---

La version 0.4.0 change les **noms techniques** de Projekt : le code et tous les contrats passent en anglais. Ce que vous lisez dans l'interface reste en français, mais ce qui est écrit dans vos fichiers `.projekt` change.

## Pourquoi

Les types de nœuds, les paramètres, les ports, les canaux, les outils du serveur MCP et les options de la ligne de commande avaient des noms français (`texture.flou`, `canaux.maths`, `ajouter_noeud`, `--sans-mcp`...). Ils sont maintenant cohérents et en anglais (`texture.blur`, `channels.math`, `add_node`, `--no-mcp`), ce qui rend le projet plus simple à partager et à faire évoluer.

Il n'y a **aucune compatibilité** : Projekt 0.4 refuse d'ouvrir un fichier de l'ancien format, avec un message qui nomme le script de conversion. Vos anciens fichiers ne sont pas perdus, il suffit de les convertir une fois.

## Ce qui change dans un fichier

| Avant | Après |
| --- | --- |
| type de nœud `texture.flou`, `audio.lecteur`, `sortie.ecran` | `texture.blur`, `audio.player`, `output.screen` |
| paramètre `vitesse`, `fichier`, `lecture` | `speed`, `file`, `playing` |
| port `entree`, `sortie` | `input`, `output` |
| canal `basses`, `attaque_basses` | `bass`, `bass_attack` |
| types de ports `Canaux`, `Geometrie`, `Valeur` | `Channels`, `Geometry`, `Value` |
| champs `nom`, `echelle`, `decalage`, `canal` | `name`, `scale`, `offset`, `channel` |

La table complète est dans `docs/dev/rename-map.json` du dépôt (lisible dans `docs/dev/glossary.md`). Le contenu de vos projets n'est pas touché : valeurs des paramètres, noms que vous avez donnés aux nœuds, textes de commentaires, code des shaders, noms de canaux de la Constante et noms des ports de vos composants restent exactement les mêmes.

## Comment convertir

Il faut Python 3 (aucune autre dépendance). Le script est `scripts/migrate-projekt.py`, dans le dépôt de Projekt.

1. **Faites une copie de sauvegarde** de votre fichier (par exemple `mon-clip.projekt.avant-anglais`).
2. **Vérifiez sans rien écrire** :

   ```sh
   python3 scripts/migrate-projekt.py --check mon-clip.projekt
   ```

   Le script liste ce qui serait renommé, et signale les noms qu'il ne connaît pas.
3. **Convertissez** en place, ou vers une copie :

   ```sh
   python3 scripts/migrate-projekt.py --in-place mon-clip.projekt
   python3 scripts/migrate-projekt.py mon-clip.projekt -o mon-clip-v4.projekt
   python3 scripts/migrate-projekt.py mon-clip.projekt autre.projekt --output-dir dossier-sortie
   ```

4. **Passez la version du format à 2** : le script ne touche pas à ce numéro. Ouvrez le fichier et remplacez la première ligne `"version": 1,` par `"version": 2,`.
5. **Ouvrez le projet** dans Projekt, ou vérifiez qu'il se charge sans fenêtre :

   ```sh
   projekt --snapshot mon-clip.projekt controle.png
   ```

Le script accepte aussi les composants enregistrés (`.projekt-comp`). Le lancer deux fois de suite ne change rien.

## Le code de vos shaders

Les noms des fonctions fournies aux shaders ont aussi changé : `echantillon` devient `sample_texture`, `u.globales` devient `u.globals`, et la fonction de matériau `materiau` devient `material` (`effet` devient `effect` dans l'ancien code par défaut du nœud Shader). Le script ne les modifie pas par défaut, pour ne pas toucher à votre code. Ajoutez l'option `--rename-shader-api` pour qu'il le fasse dans le paramètre `code` des nœuds Shader et GLSL, et dans le paramètre `shader` des nœuds Matériau :

```sh
python3 scripts/migrate-projekt.py --in-place --rename-shader-api mon-clip.projekt
```

## Si le script signale des noms inconnus

Il convertit tout ce qu'il connaît, laisse les autres noms tels quels, et termine avec le code de sortie 2. Un nom inconnu vient en général d'un fichier modifié à la main ou d'une version très ancienne. Corrigez-le à la main d'après la table de renommage, puis relancez `--check` jusqu'à ce qu'il ne reste rien.

## Ce qui change ailleurs

- **Serveur MCP** : les outils et les opérations de `apply_commands` ont des noms anglais (`get_canaux` devient `get_channels`, `ajouter_noeud` devient `add_node`, `relier` devient `connect`, les champs `noeud`, `de`, `vers` deviennent `node`, `from`, `to`). Voir la [liste des outils](../../ia/outils-mcp/). Si vous utilisez la skill `projekt-vj` ou le dossier `Claude` du paquet Windows, remplacez-les par ceux de la version 0.4.
- **Ligne de commande** : `--sans-mcp` devient `--no-mcp`, `--sans-mise-a-jour` devient `--no-update`, `--catalogue-json` devient `--catalog-json`.
- **Variables d'environnement** : `PROJEKT_SANS_GPU` devient `PROJEKT_NO_GPU`, `PROJEKT_EXEMPLES` devient `PROJEKT_EXAMPLES`, `PROJEKT_MISE_A_JOUR` devient `PROJEKT_UPDATE`, et ainsi de suite (`PROJEKT_MCP=non` devient `PROJEKT_MCP=no`).
- **Projets d'exemple** : ceux livrés avec Projekt sont déjà convertis.
