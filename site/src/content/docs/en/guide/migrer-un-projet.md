---
title: Migrate an old project
description: Convert a .projekt file from version 0.3 to the new format of version 0.4, with the migrate-projekt.py script.
sidebar:
  order: 11
---

Version 0.4.0 changes the **technical names** of Projekt: the code and all the contracts switch to English. The change affects what is written in your `.projekt` files.

## Why

Node types, parameters, ports, channels, MCP server tools and command line options had French names (`texture.flou`, `canaux.maths`, `ajouter_noeud`, `--sans-mcp`...). They are now consistent and in English (`texture.blur`, `channels.math`, `add_node`, `--no-mcp`), which makes the project easier to share and to grow.

There is **no backward compatibility**: Projekt 0.4 refuses to open a file in the old format, with a message that names the conversion script. Your old files are not lost, you only need to convert them once.

## What changes in a file

| Before | After |
| --- | --- |
| node type `texture.flou`, `audio.lecteur`, `sortie.ecran` | `texture.blur`, `audio.player`, `output.screen` |
| parameter `vitesse`, `fichier`, `lecture` | `speed`, `file`, `playing` |
| port `entree`, `sortie` | `input`, `output` |
| channel `basses`, `attaque_basses` | `bass`, `bass_attack` |
| port types `Canaux`, `Geometrie`, `Valeur` | `Channels`, `Geometry`, `Value` |
| fields `nom`, `echelle`, `decalage`, `canal` | `name`, `scale`, `offset`, `channel` |

The full table is in `docs/dev/rename-map.json` in the repository (readable in `docs/dev/glossary.md`). The content of your projects is not touched: parameter values, the names you gave to nodes, comment texts, shader code, Constant channel names and the port names of your components stay exactly the same.

## How to convert

You need Python 3 (no other dependency). The script is `scripts/migrate-projekt.py`, in the Projekt repository.

1. **Make a backup copy** of your file (for example `my-clip.projekt.before-english`).
2. **Check without writing anything**:

   ```sh
   python3 scripts/migrate-projekt.py --check my-clip.projekt
   ```

   The script lists what would be renamed, and reports the names it does not know.
3. **Convert** in place, or to a copy:

   ```sh
   python3 scripts/migrate-projekt.py --in-place my-clip.projekt
   python3 scripts/migrate-projekt.py my-clip.projekt -o my-clip-v4.projekt
   python3 scripts/migrate-projekt.py my-clip.projekt other.projekt --output-dir output-folder
   ```

4. **Set the format version to 2**: the script does not touch this number. Open the file and replace the first line `"version": 1,` with `"version": 2,`.
5. **Open the project** in Projekt, or check that it loads without a window:

   ```sh
   projekt --snapshot my-clip.projekt check.png
   ```

The script also accepts saved components (`.projekt-comp`). Running it twice in a row changes nothing.

## Your shader code

The names of the functions provided to shaders have changed too: `echantillon` becomes `sample_texture`, `u.globales` becomes `u.globals`, and the material function `materiau` becomes `material` (`effet` becomes `effect` in the old default code of the Shader node). The script does not change them by default, so that your code is not touched. Add the `--rename-shader-api` option to have it do so in the `code` parameter of Shader and GLSL nodes, and in the `shader` parameter of Material nodes:

```sh
python3 scripts/migrate-projekt.py --in-place --rename-shader-api my-clip.projekt
```

## If the script reports unknown names

It converts everything it knows, leaves the other names as they are, and ends with exit code 2. An unknown name usually comes from a file edited by hand or from a very old version. Fix it by hand using the rename table, then run `--check` again until nothing is left.

## What changes elsewhere

- **MCP server**: the tools and the `apply_commands` operations have English names (`get_canaux` becomes `get_channels`, `ajouter_noeud` becomes `add_node`, `relier` becomes `connect`, the fields `noeud`, `de`, `vers` become `node`, `from`, `to`). See the [list of tools](../../ia/outils-mcp/). If you use the `projekt-vj` skill or the `Claude` folder of the Windows package, replace them with those of version 0.4.
- **Command line**: `--sans-mcp` becomes `--no-mcp`, `--sans-mise-a-jour` becomes `--no-update`, `--catalogue-json` becomes `--catalog-json`.
- **Environment variables**: `PROJEKT_SANS_GPU` becomes `PROJEKT_NO_GPU`, `PROJEKT_EXEMPLES` becomes `PROJEKT_EXAMPLES`, `PROJEKT_MISE_A_JOUR` becomes `PROJEKT_UPDATE`, and so on (`PROJEKT_MCP=non` becomes `PROJEKT_MCP=no`).
- **Example projects**: those shipped with Projekt are already converted.
