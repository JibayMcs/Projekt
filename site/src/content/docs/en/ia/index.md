---
title: Claude and MCP
description: Control Projekt with Claude through the built-in MCP server.
sidebar:
  order: 0
---

Projekt contains an **MCP server**: an assistant such as Claude can see the graph open in your window, add nodes, write shaders, bind parameters to the music, look at the result through snapshots and undo its changes. You describe what you want in plain words, and Claude acts in your project.

## Pages in this section

| Page | Content |
| --- | --- |
| [What MCP lets you do](./ce-que-permet-le-mcp/) | what Claude can do, and how everything can be undone |
| [Set up with Claude Desktop](./claude-desktop/) | Node.js, mcp-remote, PowerShell script, manual setup |
| [Set up with Claude Code](./claude-code/) | one command or a `.mcp.json` file |
| [The projekt-vj skill](./skill-projekt-vj/) | teach Claude to work well with Projekt |
| [Examples and best practices](./exemples-et-bonnes-pratiques/) | what to ask, how to check, how to undo |
| [List of MCP tools](./outils-mcp/) | all the tools, one by one |

## In two minutes

1. Start **Projekt**: the server starts with it, at `http://127.0.0.1:47811/mcp`, on your computer only.
2. Connect Claude: [Claude Desktop](./claude-desktop/) or [Claude Code](./claude-code/).
3. Ask for example: "Describe the graph open in Projekt, then take a snapshot of the output."
4. If you don't like a change: **Ctrl+Z** in Projekt.
