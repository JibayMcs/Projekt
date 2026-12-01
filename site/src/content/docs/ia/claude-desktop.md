---
title: Installer avec Claude Desktop
description: Brancher Claude Desktop sur Projekt avec Node.js, mcp-remote et le script PowerShell fourni.
sidebar:
  order: 2
---

Claude Desktop ne lance que des serveurs en ligne de commande. Pour joindre le serveur de Projekt, on passe par un petit pont, **mcp-remote**, qui tourne avec Node.js. Le paquet Windows de Projekt contient un dossier `Claude` avec tout le nécessaire.

## 1. Prérequis

1. **Claude Desktop** pour Windows : [claude.ai/download](https://claude.ai/download).
2. **Node.js LTS** (il fournit `npx`) : [nodejs.org](https://nodejs.org/). Après l'installation, fermez puis rouvrez Claude Desktop pour qu'il voie `npx`.
3. Vérifiez dans un terminal : `npx --version` doit afficher un numéro de version.

## 2. Déclarer Projekt dans Claude Desktop

### Méthode automatique (recommandée)

1. Dans le dossier `Claude` du paquet, faites un clic droit sur **`installer-mcp-claude-desktop.ps1`**.
2. Choisissez **Exécuter avec PowerShell**.

Le script ajoute le serveur `projekt` à la configuration de Claude Desktop **sans toucher à vos autres serveurs**. Une copie `.bak` de l'ancien fichier est gardée. Si `npx` est introuvable, il vous prévient d'installer Node.js.

Le fichier de configuration ne se trouve pas au même endroit selon la façon dont Claude Desktop a été installé : `%APPDATA%\Claude` pour l'installateur classique, `%LOCALAPPDATA%\Claude-Data\claude_…` pour les versions récentes, ou le dossier du paquet Microsoft Store. Le script cherche à tous ces endroits et modifie le fichier le plus récent. Il crée aussi le bloc `mcpServers` s'il n'existe pas encore, ce qui est le cas d'un fichier neuf.

S'il ne trouve aucun fichier, ouvrez d'abord Claude Desktop : **Paramètres, Développeur, Modifier la configuration** crée le fichier. Relancez ensuite le script, ou donnez-lui le chemin exact :

```powershell
powershell -ExecutionPolicy Bypass -File .\installer-mcp-claude-desktop.ps1 -Path "C:\chemin\vers\claude_desktop_config.json"
```

Si Windows bloque le script, ouvrez PowerShell dans ce dossier et lancez :

```powershell
powershell -ExecutionPolicy Bypass -File .\installer-mcp-claude-desktop.ps1
```

### Méthode manuelle

1. Dans Claude Desktop : **Paramètres, Développeur, Modifier la configuration**. C'est le moyen le plus sûr de tomber sur le bon fichier `claude_desktop_config.json` : son dossier change selon l'installation (`%APPDATA%\Claude`, ou `%LOCALAPPDATA%\Claude-Data\claude_…` pour les versions récentes).
2. Ajoutez l'entrée `projekt` dans `mcpServers`. Un fichier neuf n'a pas encore de bloc `mcpServers` : ajoutez-le tel quel :

```json
{
  "mcpServers": {
    "projekt": {
      "command": "cmd",
      "args": ["/c", "npx", "-y", "mcp-remote", "http://127.0.0.1:47811/mcp"]
    }
  }
}
```

`cmd /c` est nécessaire sous Windows : `npx` est un script que Claude Desktop ne peut pas lancer directement. Si le fichier contient déjà d'autres serveurs, ajoutez seulement l'entrée `projekt` à côté d'eux, sans oublier la virgule.

## 3. Démarrer dans le bon ordre

1. **Lancez Projekt d'abord** : le serveur MCP démarre avec lui.
2. **Quittez complètement Claude Desktop** (icône de la barre des tâches, puis Quitter), et relancez-le. La configuration n'est lue qu'au démarrage.
3. Dans une conversation, ouvrez le bouton des outils : `projekt` doit apparaître, avec ses outils (`get_graph`, `apply_commands`, `snapshot`...).

Si Projekt est fermé, l'outil apparaît en erreur : relancez Projekt, puis Claude Desktop.

## 4. Installer la skill

Importez la skill [projekt-vj](../skill-projekt-vj/) pour que Claude connaisse les bonnes méthodes.

## 5. Essai rapide

Projekt ouvert sur un projet, demandez à Claude :

> Décris le graphe ouvert dans Projekt, puis fais une capture de la sortie.

Puis, par exemple :

> Rends la forme un peu plus lumineuse pendant les kicks et montre-moi une capture.

Chaque modification de Claude s'annule avec **Ctrl+Z** dans Projekt.

## Dépannage

| Symptôme | Cause probable |
| --- | --- |
| `projekt` absent des outils | Claude Desktop n'a pas été relancé complètement, ou le JSON est invalide (virgule en trop). Consultez les journaux dans Paramètres, Développeur. |
| Erreur `spawn npx ENOENT` | Node.js n'est pas installé, ou `cmd /c` a été oublié. |
| Connexion refusée | Projekt n'est pas lancé, ou lancé avec `--no-mcp`, ou une autre instance tient déjà le port 47811. |
| Autre port | Lancez Projekt avec `PROJEKT_MCP_PORT=5000` et changez l'adresse dans la configuration. |
| Pare-feu | Rien à ouvrir : tout reste sur `127.0.0.1`. |
