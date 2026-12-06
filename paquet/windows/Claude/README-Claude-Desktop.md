# Piloter Projekt avec Claude Desktop (Windows)

Projekt contient un serveur MCP : Claude peut lire le graphe de nœuds, ajouter des nœuds, écrire
des shaders, lier des paramètres à la musique, prendre des captures de la sortie et annuler ses
modifications. Le serveur démarre avec Projekt et n'écoute que sur la machine
(`http://127.0.0.1:47811/mcp`).

Claude Desktop lance ses serveurs MCP locaux comme des programmes en ligne de commande. Pour
joindre le serveur HTTP de Projekt, on passe par le petit pont **mcp-remote** (Node.js).

## 1. Prérequis

1. **Claude Desktop** pour Windows : https://claude.ai/download
2. **Node.js LTS** (fournit `npx`) : https://nodejs.org/ ; après l'installation, fermer puis
   rouvrir Claude Desktop pour qu'il voie `npx`.
   Vérifier dans un terminal : `npx --version`.

## 2. Déclarer Projekt dans Claude Desktop

### Méthode automatique

Clic droit sur `installer-mcp-claude-desktop.ps1` puis « Exécuter avec PowerShell ».
Le script ajoute le serveur `projekt` au fichier de configuration de Claude Desktop **sans
toucher aux autres serveurs** (une copie `.bak` de l'ancien fichier est gardée).

Si Windows bloque le script : ouvrir PowerShell dans ce dossier et lancer
`powershell -ExecutionPolicy Bypass -File .\installer-mcp-claude-desktop.ps1`.

Le dossier du fichier de configuration change selon l'installation de Claude Desktop
(`%APPDATA%\Claude`, ou `%LOCALAPPDATA%\Claude-Data\claude_...` pour les versions récentes, ou le
dossier du paquet Microsoft Store) : le script cherche partout et modifie le plus récent, et crée
le bloc `mcpServers` s'il manque. S'il ne trouve rien, ouvrir d'abord Claude Desktop, Paramètres,
Développeur, Modifier la configuration (cela crée le fichier), ou lui donner le chemin :
`powershell -ExecutionPolicy Bypass -File .\installer-mcp-claude-desktop.ps1 -Path "C:\...\claude_desktop_config.json"`.

### Méthode manuelle

Dans Claude Desktop : **Paramètres, Développeur, Modifier la configuration**. Cela ouvre le bon
`claude_desktop_config.json`, quel que soit son dossier. Ajouter l'entrée `projekt` dans
`mcpServers`, et créer ce bloc s'il n'existe pas encore (voir `claude_desktop_config.exemple.json`) :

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

`cmd /c` est nécessaire sous Windows : `npx` est un script `.cmd` que Claude Desktop ne lance
pas directement.

### Ensuite

1. **Lancer Projekt d'abord** (le serveur MCP démarre avec lui).
2. **Quitter complètement Claude Desktop** (icône de la barre des tâches, Quitter), puis le
   relancer : la configuration n'est lue qu'au démarrage.
3. Dans une conversation, le bouton des outils (curseurs) doit lister `projekt` avec ses
   outils (`get_graph`, `apply_commands`, `snapshot`...).

Si Projekt est fermé, l'outil apparaît en erreur : relancer Projekt puis Claude Desktop.

## 3. La skill Projekt

Le dossier `skills/projekt-vj` (et son archive `projekt-vj.zip`) apprend à Claude comment
travailler avec Projekt : ordre des outils, conventions des shaders WGSL, canaux audio et
Ableton, rétroaction, vérification par capture.

Installation : **Paramètres, Capacités** (ou « Skills »), **Importer une skill**, choisir
`projekt-vj.zip`. Les skills doivent être activées dans les paramètres (exécution de code
activée).

## 4. Instructions pour un clip

Pour que Claude connaisse un clip précis (rôle de chaque nœud, paramètres du shader, intentions
artistiques), créer un **Projet** dans Claude Desktop et écrire ces explications dans ses
**instructions**. (Avec Claude Code, un fichier `CLAUDE.md` placé dans le dossier du clip est lu
automatiquement quand on ouvre le dossier.)

## 5. Essai rapide

Projekt ouvert sur un projet (par exemple `examples\v3\demo.projekt`), demander à Claude :

> Décris le graphe ouvert dans Projekt, puis fais une capture de la sortie.

puis par exemple :

> Rends les ondes plus rapides et montre-moi une capture.

Chaque modification de Claude s'annule avec **Ctrl+Z** dans Projekt (un lot = un Ctrl+Z).

## Dépannage

| Symptôme | Cause probable |
| --- | --- |
| `projekt` absent des outils | Claude Desktop pas relancé complètement, ou JSON invalide (virgule en trop). Voir Paramètres, Développeur, journaux. |
| Erreur `spawn npx ENOENT` | Node.js absent, ou `cmd /c` oublié. |
| Connexion refusée | Projekt n'est pas lancé, ou lancé avec `--no-mcp`, ou une autre instance tient déjà le port 47811. |
| Autre port | Lancer Projekt avec `PROJEKT_MCP_PORT=5000` et changer l'URL dans la configuration. |
| Pare-feu | Rien à ouvrir : tout reste sur `127.0.0.1`. |
