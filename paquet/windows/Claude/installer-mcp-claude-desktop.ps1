# Adds the Projekt MCP server to the Claude Desktop configuration (Windows).
# Other declared servers are kept; the previous file is copied to .bak.
#
# The configuration file is not always in the same place, depending on how Claude Desktop was
# installed: %APPDATA%\Claude (classic installer), %LOCALAPPDATA%\Claude-Data\<profile>\
# (recent versions), or the MSIX package folder. The script looks in all of them and keeps the
# most recently modified file. Force a path with: -Path "C:\...\claude_desktop_config.json"
param([string]$Path = "")

$ErrorActionPreference = "Stop"
$name = "claude_desktop_config.json"
$url = "http://127.0.0.1:47811/mcp"

function Find-Config {
    $found = @()
    $direct = Join-Path $env:APPDATA "Claude\$name"
    if (Test-Path $direct) { $found += Get-Item $direct }
    $roots = @(
        (Join-Path $env:LOCALAPPDATA "Claude-Data"),
        (Join-Path $env:LOCALAPPDATA "Claude"),
        (Join-Path $env:LOCALAPPDATA "AnthropicClaude")
    )
    foreach ($root in $roots) {
        if (Test-Path $root) {
            $found += Get-ChildItem -Path $root -Filter $name -Recurse -Depth 4 -File -ErrorAction SilentlyContinue
        }
    }
    $packages = Join-Path $env:LOCALAPPDATA "Packages"
    if (Test-Path $packages) {
        Get-ChildItem -Path $packages -Directory -Filter "*Claude*" -ErrorAction SilentlyContinue | ForEach-Object {
            $found += Get-ChildItem -Path $_.FullName -Filter $name -Recurse -Depth 6 -File -ErrorAction SilentlyContinue
        }
    }
    return $found | Sort-Object FullName -Unique | Sort-Object LastWriteTime -Descending
}

if (-not (Get-Command npx -ErrorAction SilentlyContinue)) {
    Write-Host "Attention : npx est introuvable. Installez Node.js LTS (https://nodejs.org/) puis relancez ce script." -ForegroundColor Yellow
}

if ($Path -ne "") {
    $file = $Path
} else {
    $candidates = @(Find-Config)
    if ($candidates.Count -eq 0) {
        Write-Host "Fichier $name introuvable." -ForegroundColor Yellow
        Write-Host "Ouvrez Claude Desktop : Parametres, Developpeur, Modifier la configuration."
        Write-Host "Cela cree le fichier et ouvre son dossier. Relancez ensuite ce script, ou donnez son chemin :"
        Write-Host "  powershell -ExecutionPolicy Bypass -File .\installer-mcp-claude-desktop.ps1 -Path `"<chemin du fichier>`""
        Read-Host "Entree pour fermer"
        exit 1
    }
    $file = $candidates[0].FullName
    if ($candidates.Count -gt 1) {
        Write-Host "Plusieurs configurations trouvees, la plus recente est utilisee :" -ForegroundColor Yellow
        $candidates | ForEach-Object { Write-Host "  $($_.FullName)" }
    }
}

New-Item -ItemType Directory -Force -Path (Split-Path $file -Parent) | Out-Null

if (Test-Path $file) {
    Copy-Item $file "$file.bak" -Force
    $text = Get-Content $file -Raw -Encoding UTF8
    if ([string]::IsNullOrWhiteSpace($text)) { $config = [pscustomobject]@{} }
    else { $config = $text | ConvertFrom-Json }
} else {
    $config = [pscustomobject]@{}
}

# A fresh file has no "mcpServers" block: create it.
if (-not ($config.PSObject.Properties.Name -contains "mcpServers") -or $null -eq $config.mcpServers) {
    $config | Add-Member -MemberType NoteProperty -Name mcpServers -Value ([pscustomobject]@{}) -Force
}

$server = [pscustomobject]@{
    command = "cmd"
    args    = @("/c", "npx", "-y", "mcp-remote", $url)
}

if ($config.mcpServers.PSObject.Properties.Name -contains "projekt") {
    $config.mcpServers.projekt = $server
} else {
    $config.mcpServers | Add-Member -MemberType NoteProperty -Name projekt -Value $server
}

$json = $config | ConvertTo-Json -Depth 20
[System.IO.File]::WriteAllText($file, $json, (New-Object System.Text.UTF8Encoding($false)))

Write-Host "Serveur 'projekt' ajoute dans $file" -ForegroundColor Green
Write-Host "1. Lancez Projekt."
Write-Host "2. Quittez completement Claude Desktop (barre des taches, Quitter) puis relancez-le."
Read-Host "Entree pour fermer"
