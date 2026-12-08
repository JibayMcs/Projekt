---
title: Sortie et performance
description: Envoyer l'image sur un écran ou un projecteur, surveiller la fluidité, et les outils en ligne de commande.
sidebar:
  order: 8
---

## Envoyer l'image sur un écran

Le nœud **Sortie écran** (`output.screen`) est la porte de sortie. Chaque nœud de ce type a sa **propre fenêtre**. Vous pouvez donc avoir une sortie pour le projecteur et une autre pour un écran de contrôle.

1. Reliez l'image voulue à l'entrée `input` de la Sortie écran.
2. Menu **Sortie** : cochez la fenêtre de la sortie. Une fenêtre s'ouvre (« Ouvrir toutes les sorties » les ouvre toutes).
3. À côté, choisissez l'**écran** : c'est le paramètre `screen` du nœud. `0` veut dire « l'écran où se trouve la fenêtre », `1` le premier écran détecté, `2` le deuxième, etc.
4. Appuyez sur **F11** (ou cochez « Plein écran » dans le menu) : la sortie occupe tout l'écran choisi.

**Exemple pour un concert.** Votre portable est l'écran 1, le projecteur est l'écran 2. Réglez `screen` sur 2 sur la Sortie écran, puis F11. L'image est au projecteur, et l'éditeur reste sur votre portable.

Vous avez branché le projecteur après le lancement ? Menu **Sortie**, **Détecter les écrans**.

### La résolution

La résolution du projet se règle dans le menu **Sortie** (1920 x 1080 pour un nouveau projet). Réglez-la sur celle de votre projecteur. Une résolution plus basse rend le projet plus léger.

## Surveiller la fluidité

Pour un live, il faut une image régulière. Projekt vous montre où il en est.

- **La barre d'outils** affiche les **images par seconde** (i/s) avec une pastille : verte (tout va bien), ambre (juste), rouge (ça rame). Une barre montre le coût par rapport au budget d'une image à 60 i/s.
- **Le panneau Performance** : menu **Vue**, cochez « Panneau Performance ». Il donne le temps GPU par image, la cadence de la sortie, et la liste des nœuds **triés par coût**. Cliquez sur un nœud de la liste pour le sélectionner dans l'éditeur.
- **Le coût sur les nœuds** : menu **Vue**, « Coût GPU sur les nœuds ». Chaque nœud montre un petit badge de temps, coloré selon sa part du budget.

### Que faire si ça rame ?

1. Ouvrez le panneau Performance et repérez le nœud en tête de liste.
2. Réduisez ce qu'il coûte : un `radius` de flou plus petit, une `quality` plus basse, moins d'objets en 3D, `msaa` à Aucun.
3. Baissez la résolution du projet (menu **Sortie**).
4. Passez le mode d'aperçu des nœuds sur « Sortie seule » ou « Figés » : seuls les nœuds qui alimentent la sortie (et les aperçus épinglés) sont calculés, les miniatures des autres nœuds ne bougent plus. En « Figés », même les miniatures des sorties restent immobiles, sauf si vous les épinglez. C'est le mode le plus léger pour un spectacle.
5. Pour une vidéo lourde (4K), vérifiez que le décodage matériel est actif (voir [dépannage](../depannage/)).

### La cadence de rendu

Dans la barre d'outils, vous pouvez limiter la cadence : `Synchro écran` (par défaut, une image par rafraîchissement de l'écran), `30`, `60` ou `120` images par seconde, ou `Illimitée`. Le mode **Illimité** sert à mesurer ce que coûte vraiment une image : ne l'utilisez pas en spectacle.

## Les options en ligne de commande

Projekt se lance aussi depuis un terminal (une invite de commandes sous Windows). Voici les options utiles.

| Commande | Effet |
|---|---|
| `projekt mon-projet.projekt` | ouvre l'interface sur ce projet |
| `projekt --version` | affiche la version, puis quitte |
| `projekt --info` | affiche la carte graphique choisie et le moteur, puis quitte |
| `projekt --snapshot projet.projekt image.png` | rend la sortie dans un fichier PNG, sans ouvrir de fenêtre |
| `projekt --snapshot projet.projekt image.png --snapshot-position 300` | idem, en simulant Ableton arrêté à la position 300 (en noires) ; `--bpm`, `--link-slot` et `--warmup` [complètent la simulation](../enregistrer-exporter-video/#simuler-ableton-et-rejouer-létat) |
| `projekt --bench projet.projekt` | mesure sans fenêtre ce que coûte le projet image par image (300 images simulées à 60 i/s), puis quitte ; voir ci-dessous |
| `projekt --no-mcp` | ne démarre pas le serveur MCP (utile seulement si vous n'utilisez pas Claude) |
| `projekt --help` | affiche cette aide |

Sous Linux, remplacez `projekt` par `./projekt.sh` dans toutes ces commandes (le lanceur règle l'accès aux bibliothèques ffmpeg de l'archive, voir son `README.txt`).

**`--info`** répond par exemple par le nom de votre carte graphique. Si vous voyez la carte intégrée au lieu de la carte puissante, voir la page [Installer](../installer/).

**`--snapshot`** est pratique pour créer une vignette de projet, ou pour vérifier un projet sans l'ouvrir. Exemple :

```
projekt --snapshot examples/v3/demo.projekt demo.png
```

Un nœud en erreur (une vidéo introuvable, par exemple) est signalé dans le terminal, et l'image est rendue quand même.

**`--bench`** sert à comparer deux réglages, ou deux versions de Projekt, sur le même projet. Il affiche le temps de calcul processeur par image (moyenne, 95e centile, maximum), le temps GPU, les nœuds les plus coûteux et le nombre de nœuds recalculés par image. Le projet n'est que lu. Options utiles :

- `--preview-mode all|output|hover|frozen` : mesure la charge d'un mode d'aperçu (`all`, tous les aperçus animés, par défaut ; `output` ou `frozen` pour la charge d'un spectacle) ;
- `--frames 600` : nombre d'images mesurées ;
- `--json rapport.json` : écrit aussi le rapport dans un fichier, pour comparer plus tard.

```
projekt --bench mon-projet.projekt --preview-mode frozen --json rapport.json
```

Sous Windows, tapez `projekt.exe` au lieu de `projekt`, depuis le dossier de Projekt.

### Choisir le moteur graphique : PROJEKT_BACKEND

Projekt choisit tout seul le moteur graphique. Si votre machine fait des siennes, vous pouvez en imposer un avec la variable `PROJEKT_BACKEND`. Les valeurs possibles : `vulkan`, `dx12` (Windows), `metal` (Mac), `gl`.

Sous Windows (invite de commandes), dans le dossier de Projekt :

```
set PROJEKT_BACKEND=vulkan
projekt.exe
```

Sous Linux :

```
PROJEKT_BACKEND=vulkan ./projekt.sh
```

Pour vérifier que le choix est pris en compte, lancez d'abord `projekt --info` (`./projekt.sh --info` sous Linux) de la même façon : la ligne affichée donne le moteur utilisé.

## Ensuite

Ouvrez l'[exemple fourni](../exemples/) pour essayer tout cela sur un vrai projet.
