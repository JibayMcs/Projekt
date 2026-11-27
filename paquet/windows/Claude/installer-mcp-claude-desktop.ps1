# Ajoute le serveur MCP de Projekt a la configuration de Claude Desktop (Windows).
# Les autres serveurs deja declares sont conserves ; l'ancien fichier est copie en .bak.
$ErrorActionPreference = "Stop"

$dossier = Join-Path $env:APPDATA "Claude"
$fichier = Join-Path $dossier "claude_desktop_config.json"
$url = "http://127.0.0.1:47811/mcp"

if (-not (Get-Command npx -ErrorAction SilentlyContinue)) {
    Write-Host "Attention : npx est introuvable. Installez Node.js LTS (https://nodejs.org/) puis relancez ce script." -ForegroundColor Yellow
}

New-Item -ItemType Directory -Force -Path $dossier | Out-Null

if (Test-Path $fichier) {
    Copy-Item $fichier "$fichier.bak" -Force
    $texte = Get-Content $fichier -Raw -Encoding UTF8
    if ([string]::IsNullOrWhiteSpace($texte)) { $config = [pscustomobject]@{} }
    else { $config = $texte | ConvertFrom-Json }
} else {
    $config = [pscustomobject]@{}
}

if (-not ($config.PSObject.Properties.Name -contains "mcpServers")) {
    $config | Add-Member -MemberType NoteProperty -Name mcpServers -Value ([pscustomobject]@{})
}

$serveur = [pscustomobject]@{
    command = "cmd"
    args    = @("/c", "npx", "-y", "mcp-remote", $url)
}

if ($config.mcpServers.PSObject.Properties.Name -contains "projekt") {
    $config.mcpServers.projekt = $serveur
} else {
    $config.mcpServers | Add-Member -MemberType NoteProperty -Name projekt -Value $serveur
}

$json = $config | ConvertTo-Json -Depth 20
[System.IO.File]::WriteAllText($fichier, $json, (New-Object System.Text.UTF8Encoding($false)))

Write-Host "Serveur 'projekt' ajoute dans $fichier" -ForegroundColor Green
Write-Host "1. Lancez Projekt."
Write-Host "2. Quittez completement Claude Desktop (barre des taches, Quitter) puis relancez-le."
Read-Host "Entree pour fermer"
