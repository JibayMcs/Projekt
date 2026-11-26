# Projekt Link (plugin VST3)

Plugin VST3 pour Windows x64, écrit en Rust avec [nih-plug](https://github.com/robbert-vdh/nih-plug). Posé sur des pistes d'Ableton (ou de tout hôte VST3), il envoie à Projekt, en OSC sur UDP, les notes, 8 macros automatisables, le niveau audio de la piste et la position du transport. Le protocole est décrit dans [`docs/projekt-link.md`](../../docs/projekt-link.md).

Le binaire `Projekt Link.vst3` contient trois plugins :

- **Projekt Link Notes** (instrument) : reçoit les notes MIDI et sort du silence en stéréo.
- **Projekt Link FX** (effet audio stéréo) : laisse passer le son tel quel et envoie le niveau RMS et la crête de la piste.

- **Projekt Link Master** (effet audio stéréo) : à poser **une seule fois, sur la piste Master**. Il laisse passer le son, porte les commandes de scène, de noir et de capture, et envoie le son du master à Projekt pendant une capture.

Les trois ont le paramètre **Slot**, les macros **Macro 1** à **Macro 8**, et envoient le transport. Il n'y a pas encore d'interface graphique : l'hôte affiche son éditeur générique de paramètres (la fenêtre du Master viendra dans une tâche suivante, sur l'API interne déjà en place).

## Installation

1. Construire le bundle (voir plus bas) ou récupérer le dossier `Projekt Link.vst3`.
2. Copier ce dossier dans `C:\Program Files\Common Files\VST3`.
3. Démarrer Projekt, puis l'hôte.

## Réglages dans Ableton Live

1. Préférences, **Plug-ins** : activer **Utiliser les dossiers de plug-ins VST3** (et le dossier système VST3 si besoin).
2. Cliquer sur **Rescanner**. Les deux plugins apparaissent dans Plug-ins, sous « Projekt Link Notes » (instruments) et « Projekt Link FX » (effets).
3. **Notes** : Ableton ne transmet pas le MIDI aux effets audio VST, d'où l'instrument. Deux possibilités :
   - sur la piste MIDI à suivre, mettre le synthé et Projekt Link Notes dans deux chaînes parallèles d'un **Instrument Rack** ;
   - ou créer une piste MIDI dédiée avec Projekt Link Notes et régler son entrée **MIDI From** sur la piste à suivre.
4. **FX** : poser Projekt Link FX sur les pistes audio dont on veut le niveau. Le son n'est pas modifié.
5. **Master** : poser « Projekt Link Master » (effets) sur la piste Master, une seule fois.
5. **Master** : poser « Projekt Link Master » (effets) sur la piste Master, une seule fois.

## Notion de Slot

Chaque instance a un paramètre **Slot** (entier de 1 à 16, 1 par défaut). C'est l'identité de la piste côté Projekt, qui permet de nommer les slots (« Kick », « Basse »...). Deux instances qui partagent un slot voient leurs messages se mélanger. On met en général un slot par piste, en utilisant le même slot pour le Notes et le FX d'une même piste.

## Macros

Les paramètres **Macro 1** à **Macro 8** (0 à 1) sont automatisables dans l'hôte : dessiner une enveloppe d'automation, les assigner à un bouton MIDI, ou les mapper via un rack. Projekt les reçoit comme source de modulation `link.macro` (slot + index). Une valeur est envoyée à chaque changement (seuil 0,001) et toutes les 500 ms pour resynchroniser.

## Master : paramètres, capture, lancement

Paramètres de **Projekt Link Master** (tous automatisables dans l'arrangement) :

| Paramètre | Valeurs | Effet |
|---|---|---|
| Slot | 1 à 16 (défaut **16**) | identité envoyée dans `hello` (kind `master`), comme pour les autres plugins |
| Macro 1 à 8 | 0 à 1 | macros, comme les autres plugins |
| Scène | entier 0 à 16 | 0 ne change rien ; n charge la scène n de Projekt, à chaque changement |
| Noir | 0 à 1 | fondu au noir de la sortie, à chaque changement (seuil 0,001) et toutes les 500 ms |
| Capture | interrupteur | armé : Projekt enregistre tant que le transport joue |

**Capture.** Armée, tant que le transport joue, le Master envoie le son du master en `/projekt/audio` : blocs de 512 trames (256 à 1024 selon le contrat), int16 entrelacé stéréo, avec la position en échantillons depuis le temps 0 (d'après l'hôte) et la position en temps. Un bloc partiel est envoyé à l'arrêt ou après un saut de lecture. Les blocs passent par une file sans verrou préallouée (256 blocs, environ 2,7 s à 48 kHz) ; si elle déborde (réseau ou Projekt à l'arrêt), les blocs sont perdus et comptés (`MasterApi::lost_blocks`) sans jamais bloquer le thread audio.

**Retour d'état.** Projekt répond `/projekt/status` à l'adresse source du `hello` du master : le plugin lit sur le même socket UDP que celui qui envoie. L'état partagé (`MasterApi::status`) donne connecté (status reçu il y a moins de 5 s), nom de scène, état de capture, avancement de l'export et dernier message.

**API interne (non audio), pour l'interface.** `MasterApi` (obtenue par `ProjektLinkMaster::handle().api()`) : `fullscreen(on)`, `export(width, height, fps)` (défaut 3840 x 2160 x 60 avec `export_default()`), `export_cancel()`, `status()`, `lost_blocks()` et `launch_projekt(chemin)`.

**Lancer Projekt.** `launch_projekt(chemin)` ne fait rien si Projekt répond déjà. Le chemin est conservé dans l'état du plugin (enregistré avec le Set ; vide = défaut) :

- Windows : `%LOCALAPPDATA%\Programs\Projekt\Projekt.exe`.
- Sous Wine (détecté par l'export `wine_get_version` de `ntdll`) : un chemin Unix (commençant par `/`) est lancé par `start.exe /unix <chemin>` ; le défaut est `$HOME/.local/bin/projekt` (variable HOME de Linux), sinon `/home/<utilisateur>/.local/bin/projekt`.

## Master : paramètres, capture, lancement

Paramètres de **Projekt Link Master** (tous automatisables dans l'arrangement) :

| Paramètre | Valeurs | Effet |
|---|---|---|
| Slot | 1 à 16 (défaut **16**) | identité envoyée dans `hello` (kind `master`), comme pour les autres plugins |
| Macro 1 à 8 | 0 à 1 | macros, comme les autres plugins |
| Scène | entier 0 à 16 | 0 ne change rien ; n charge la scène n de Projekt, à chaque changement |
| Noir | 0 à 1 | fondu au noir de la sortie, à chaque changement (seuil 0,001) et toutes les 500 ms |
| Capture | interrupteur | armé : Projekt enregistre tant que le transport joue |

**Capture.** Armée, tant que le transport joue, le Master envoie le son du master en `/projekt/audio` : blocs de 512 trames (256 à 1024 selon le contrat), int16 entrelacé stéréo, avec la position en échantillons depuis le temps 0 (d'après l'hôte) et la position en temps. Un bloc partiel est envoyé à l'arrêt ou après un saut de lecture. Les blocs passent par une file sans verrou préallouée (256 blocs, environ 2,7 s à 48 kHz) ; si elle déborde (réseau ou Projekt à l'arrêt), les blocs sont perdus et comptés (`MasterApi::lost_blocks`) sans jamais bloquer le thread audio.

**Retour d'état.** Projekt répond `/projekt/status` à l'adresse source du `hello` du master : le plugin lit sur le même socket UDP que celui qui envoie. L'état partagé (`MasterApi::status`) donne connecté (status reçu il y a moins de 5 s), nom de scène, état de capture, avancement de l'export et dernier message.

**API interne (non audio), pour l'interface.** `MasterApi` (obtenue par `ProjektLinkMaster::handle().api()`) : `fullscreen(on)`, `export(width, height, fps)` (défaut 3840 x 2160 x 60 avec `export_default()`), `export_cancel()`, `status()`, `lost_blocks()` et `launch_projekt(chemin)`.

**Lancer Projekt.** `launch_projekt(chemin)` ne fait rien si Projekt répond déjà. Le chemin est conservé dans l'état du plugin (enregistré avec le Set ; vide = défaut) :

- Windows : `%LOCALAPPDATA%\Programs\Projekt\Projekt.exe`.
- Sous Wine (détecté par l'export `wine_get_version` de `ntdll`) : un chemin Unix (commençant par `/`) est lancé par `start.exe /unix <chemin>` ; le défaut est `$HOME/.local/bin/projekt` (variable HOME de Linux), sinon `/home/<utilisateur>/.local/bin/projekt`.

## Réseau

- Destination : `127.0.0.1`, port **47810** par défaut.
- Pour changer de port, définir la variable d'environnement `PROJEKT_LINK_PORT` avant de lancer l'hôte (elle est lue au chargement du plugin) ; le même réglage doit être appliqué à Projekt.
- Cadences : transport et niveau environ 60 fois par seconde, présence (`hello`) toutes les 2 s. Le Master reçoit aussi `/projekt/status` sur le même socket. Le Master reçoit aussi `/projekt/status` sur le même socket.
- Rien n'est alloué, verrouillé ni envoyé sur le réseau dans le thread audio : le plugin pousse les événements dans une file sans verrou, un thread dédié les envoie.

## Compilation

Prérequis : Rust avec la cible `x86_64-pc-windows-gnu` et mingw-w64 (`x86_64-w64-mingw32-gcc`).

```sh
./build-windows.sh
```

Le script compile la DLL avec libgcc, winpthread et le runtime C liés statiquement, assemble `dist/Projekt Link.vst3/Contents/x86_64-win/Projekt Link.vst3`, puis vérifie avec `x86_64-w64-mingw32-objdump -p` que la DLL n'importe que des DLL système Windows.

Organisation :

- `src/` : crate `projekt-link-core`, sans dépendance externe (encodage et décodage OSC, file sans verrou, thread d'envoi et de réception UDP, cadences et seuils, état de Projekt, lancement). C'est lui que teste `cargo test`.
- `plugin/` : crate `projekt_link` (nih-plug) avec les trois plugins, exportés ensemble par `nih_export_vst3!`.

```sh
cargo test
```
