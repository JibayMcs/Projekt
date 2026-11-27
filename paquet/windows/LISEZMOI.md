# Projekt v3 pour Windows - paquet d'essai « Deus Ex Solaris »

## Contenu

| Dossier / fichier | Rôle |
| --- | --- |
| `Lancer Deus Ex Solaris.bat` | ouvre Projekt directement sur le clip |
| `Projekt\` | l'application : `projekt.exe`, DLL ffmpeg (vidéo), exemples, `README.txt` |
| `Deus Ex Solaris\` | le clip : projet, shader, vidéo du Soleil, mp3, `CLAUDE.md`, et `soleil.projekt` d'origine |
| `Claude\` | utiliser Projekt avec Claude Desktop : README, script d'installation du MCP, skill |

## Installation

Pas d'installateur : décompresser l'archive où l'on veut (par exemple `C:\Projekt`), en gardant
les dossiers tels quels. Rien n'est écrit ailleurs.

Prérequis : Windows 10 ou 11 x64, pilote GPU récent (DirectX 12 ou Vulkan).
Au premier lancement, Windows SmartScreen peut avertir (programme non signé) : « Informations
complémentaires », puis « Exécuter quand même ».

## Essai du clip

1. Double-cliquer `Lancer Deus Ex Solaris.bat`.
2. Jouer `Deus Ex Solaris\audio\Deus Ex Solaris.mp3` dans VLC (ou tout lecteur) : Projekt
   analyse le son de la **sortie système** (ce que la machine joue).
3. Mettre la sortie en plein écran depuis Projekt, regarder la barre d'état (images par
   seconde, temps GPU) et le panneau Performance.

Points à vérifier sous Windows :
- la vidéo UHD du Soleil se lit et reste fluide (décodage matériel D3D11VA ou NVDEC) ;
- l'analyse de la sortie système réagit à la musique (loopback WASAPI) ;
- le crâne se devine dans le plasma et ressort sur les kicks et à la montée ;
- le serveur MCP répond (voir `Claude\README-Claude-Desktop.md`).

En ligne de commande, dans `Projekt\` :
- `projekt.exe --info` affiche la carte graphique et le backend choisis ;
- `projekt.exe --snapshot "..\Deus Ex Solaris\deus-ex-solaris.projekt" essai.png` rend une
  image sans fenêtre ;
- `set PROJEKT_BACKEND=vulkan` avant de lancer force Vulkan (ou `dx12`).

## Claude Desktop

Voir `Claude\README-Claude-Desktop.md` : Node.js, script `installer-mcp-claude-desktop.ps1`,
skill `projekt-vj.zip`, et `Deus Ex Solaris\CLAUDE.md` à coller dans les instructions d'un
Projet Claude.
