---
title: Set up with Claude Desktop
description: Connect Claude Desktop to Projekt with Node.js, mcp-remote and the provided PowerShell script.
sidebar:
  order: 2
---

Claude Desktop only runs command-line servers. To reach the Projekt server, you go through a small bridge, **mcp-remote**, which runs with Node.js. The Projekt Windows package contains a `Claude` folder with everything you need.

## 1. Requirements

1. **Claude Desktop** for Windows: [claude.ai/download](https://claude.ai/download).
2. **Node.js LTS** (it provides `npx`): [nodejs.org](https://nodejs.org/). After installing it, close and reopen Claude Desktop so that it can see `npx`.
3. Check in a terminal: `npx --version` must show a version number.

## 2. Declare Projekt in Claude Desktop

### Automatic method (recommended)

1. In the `Claude` folder of the package, right-click **`installer-mcp-claude-desktop.ps1`**.
2. Choose **Run with PowerShell**.

The script adds the `projekt` server to the Claude Desktop configuration **without touching your other servers**. It keeps a `.bak` copy of the old file. If `npx` cannot be found, it tells you to install Node.js.

The location of the configuration file depends on how Claude Desktop was installed: `%APPDATA%\Claude` for the classic installer, `%LOCALAPPDATA%\Claude-Data\claude_…` for recent versions, or the folder of the Microsoft Store package. The script looks in all these places and edits the most recent file. It also creates the `mcpServers` block if it does not exist yet, which is the case for a new file.

If it finds no file, open Claude Desktop first: **Settings, Developer, Edit Config** creates the file. Then run the script again, or give it the exact path:

```powershell
powershell -ExecutionPolicy Bypass -File .\installer-mcp-claude-desktop.ps1 -Path "C:\path\to\claude_desktop_config.json"
```

If Windows blocks the script, open PowerShell in this folder and run:

```powershell
powershell -ExecutionPolicy Bypass -File .\installer-mcp-claude-desktop.ps1
```

### Manual method

1. In Claude Desktop: **Settings, Developer, Edit Config**. This is the safest way to find the right `claude_desktop_config.json` file: its folder depends on the installation (`%APPDATA%\Claude`, or `%LOCALAPPDATA%\Claude-Data\claude_…` for recent versions).
2. Add the `projekt` entry to `mcpServers`. A new file has no `mcpServers` block yet: add it as is:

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

`cmd /c` is required on Windows: `npx` is a script that Claude Desktop cannot run directly. If the file already contains other servers, only add the `projekt` entry next to them, and don't forget the comma.

## 3. Start in the right order

1. **Start Projekt first**: the MCP server starts with it.
2. **Quit Claude Desktop completely** (taskbar icon, then Quit), and start it again. The configuration is only read at startup.
3. In a conversation, open the tools button: `projekt` must appear, with its tools (`get_graph`, `apply_commands`, `snapshot`...).

If Projekt is closed, the tool shows an error: restart Projekt, then Claude Desktop.

## 4. Install the skill

Import the [projekt-vj](../skill-projekt-vj/) skill so that Claude knows the right methods.

## 5. Quick test

With Projekt open on a project, ask Claude:

> Describe the graph open in Projekt, then take a snapshot of the output.

Then, for example:

> Make the shape a bit brighter on the kicks and show me a snapshot.

Each change made by Claude can be undone with **Ctrl+Z** in Projekt.

## Troubleshooting

| Symptom | Likely cause |
| --- | --- |
| `projekt` missing from the tools | Claude Desktop was not fully restarted, or the JSON is invalid (extra comma). Check the logs in Settings, Developer. |
| `spawn npx ENOENT` error | Node.js is not installed, or `cmd /c` was forgotten. |
| Connection refused | Projekt is not running, or was started with `--no-mcp`, or another instance already holds port 47811. |
| Another port | Start Projekt with `PROJEKT_MCP_PORT=5000` and change the address in the configuration. |
| Firewall | Nothing to open: everything stays on `127.0.0.1`. |
