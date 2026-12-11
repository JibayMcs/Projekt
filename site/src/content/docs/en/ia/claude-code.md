---
title: Set up with Claude Code
description: Connect Claude Code to the Projekt MCP server, with one command or with a .mcp.json file.
sidebar:
  order: 3
---

Claude Code can talk directly to an MCP server over HTTP: no bridge and no Node.js needed.

## Method 1: one command

1. **Start Projekt** (the server starts with it).
2. In a terminal, run:

```sh
claude mcp add --transport http projekt-v3 http://127.0.0.1:47811/mcp
```

3. Start Claude Code. The Projekt tools are available (`/mcp` shows the state of the server).

This configuration is saved for your user, not in a repository.

## Method 2: a `.mcp.json` file

At the root of the folder where you start Claude Code, create `.mcp.json`:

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

Claude Code reads it when it opens the folder and asks you to approve the server.

## Another port

If you start Projekt with `PROJEKT_MCP_PORT=5000`, replace `47811` with `5000` in the command or the file.

## Troubleshooting

| Symptom | Likely cause |
| --- | --- |
| The server shows an error in `/mcp` | Projekt is not running, or was started with `--no-mcp`. Start it, then reconnect. |
| Connection refused | Another instance holds the port, or the port was changed. |
| Refused (403) | The address must be `127.0.0.1` or `localhost`. Any other name is refused for security. |

## What's next

Read [Examples and best practices](../exemples-et-bonnes-pratiques/). To make the assistant know the Projekt conventions, see [the projekt-vj skill](../skill-projekt-vj/).
