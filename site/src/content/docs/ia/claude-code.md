---
title: Installer avec Claude Code
description: Brancher Claude Code sur le serveur MCP de Projekt, en une commande ou avec un fichier .mcp.json.
sidebar:
  order: 3
---

Claude Code sait parler directement à un serveur MCP en HTTP : aucun pont ni Node.js n'est nécessaire.

## Méthode 1 : une commande

1. **Lancez Projekt** (le serveur démarre avec lui).
2. Dans un terminal, lancez :

```sh
claude mcp add --transport http projekt-v3 http://127.0.0.1:47811/mcp
```

3. Démarrez Claude Code. Les outils de Projekt sont disponibles (`/mcp` affiche l'état du serveur).

Cette configuration est enregistrée pour votre utilisateur, pas dans un dépôt.

## Méthode 2 : un fichier `.mcp.json`

À la racine du dossier où vous lancez Claude Code, créez `.mcp.json` :

```json
{
  "mcpServers": {
    "projekt-v3": {
      "type": "http",
      "url": "http://127.0.0.1:47811/mcp"
    }
  }
}
```

Claude Code le lit à l'ouverture du dossier et vous demande d'approuver le serveur.

## Un autre port

Si vous lancez Projekt avec `PROJEKT_MCP_PORT=5000`, remplacez `47811` par `5000` dans la commande ou le fichier.

## Dépannage

| Symptôme | Cause probable |
| --- | --- |
| Le serveur est en erreur dans `/mcp` | Projekt n'est pas lancé, ou lancé avec `--sans-mcp`. Lancez-le puis reconnectez. |
| Connexion refusée | Une autre instance tient le port, ou le port a été changé. |
| Refus (403) | L'adresse doit être `127.0.0.1` ou `localhost`. Un autre nom est refusé par sécurité. |

## Et ensuite

Lisez [Exemples et bonnes pratiques](../exemples-et-bonnes-pratiques/). Pour que l'assistant connaisse les conventions de Projekt, voir [la skill projekt-vj](../skill-projekt-vj/).
