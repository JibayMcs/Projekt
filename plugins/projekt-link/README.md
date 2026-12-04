# Projekt Link (plugin VST3)

Plugin VST3 pour Windows x64, écrit en Rust avec [nih-plug](https://github.com/robbert-vdh/nih-plug). Posé sur des pistes d'Ableton (ou de tout hôte VST3), il envoie à Projekt, en OSC sur UDP, les notes, 8 macros automatisables, le niveau audio de la piste et la position du transport. Le protocole est décrit dans [`docs/projekt-link.md`](../../docs/projekt-link.md).

Le binaire `Projekt Link.vst3` contient quatre plugins :

- **Projekt Link Notes** (instrument) : reçoit les notes MIDI et sort du silence en stéréo.
- **Projekt Link FX** (effet audio stéréo) : laisse passer le son tel quel et envoie le niveau RMS et la crête de la piste, ainsi que son analyse par bandes (`/projekt/analysis` : basses, médiums, aigus, niveau, attaques, ~60 fois par seconde), calculée par le même code que l'analyse locale de Projekt (crate `crates/projekt-dsp`). Paramètre **Analyse audio** (actif par défaut) pour l'éteindre.

- **Projekt Link Master** (effet audio stéréo) : à poser **une seule fois, sur la piste Master**. Il laisse passer le son, porte les commandes de scène, de noir et de capture, et envoie le son du master à Projekt pendant une capture.
- **Projekt Link Control** (instrument avec sortie MIDI) : le sens inverse. Il reçoit les valeurs que Projekt lui envoie (nœud « Contrôle Ableton ») et les joue en MIDI sur sa piste : contrôleurs, notes, pitch bend, aftertouch, program change. Voir plus bas.

Notes, FX et Master ont le paramètre **Slot**, les macros **Macro 1** à **Macro 8**, et envoient le transport. Notes et FX n'ont pas d'interface (éditeur générique de l'hôte) ; le Master a sa propre fenêtre (voir plus bas).

## Installation

1. Construire le bundle (voir plus bas) ou récupérer le dossier `Projekt Link.vst3`.
2. Copier ce dossier dans `C:\Program Files\Common Files\VST3`.
3. Démarrer Projekt, puis l'hôte.

## Réglages dans Ableton Live

1. Préférences, **Plug-ins** : activer **Utiliser les dossiers de plug-ins VST3** (et le dossier système VST3 si besoin).
2. Cliquer sur **Rescanner**. Les plugins apparaissent dans Plug-ins : « Projekt Link Notes » et « Projekt Link Control » (instruments), « Projekt Link FX » et « Projekt Link Master » (effets).
3. **Notes** : Ableton ne transmet pas le MIDI aux effets audio VST, d'où l'instrument. Deux possibilités :
   - sur la piste MIDI à suivre, mettre le synthé et Projekt Link Notes dans deux chaînes parallèles d'un **Instrument Rack** ;
   - ou créer une piste MIDI dédiée avec Projekt Link Notes et régler son entrée **MIDI From** sur la piste à suivre.
4. **FX** : poser Projekt Link FX sur les pistes audio dont on veut le niveau ou l'analyse (sur le Master pour analyser tout le morceau, indispensable quand Ableton joue par un pilote ASIO). Le son n'est pas modifié.
5. **Master** : poser « Projekt Link Master » (effets) sur la piste Master, une seule fois.
6. **Control** : voir la section suivante.

## Control : piloter Ableton depuis Projekt

**Projekt Link Control** joue en MIDI les valeurs envoyées par le nœud **Contrôle Ableton** (`ableton.control`) de Projekt, sans port MIDI virtuel ni loopMIDI : tout passe par Projekt Link.

Mise en place dans Ableton :

1. Créer une piste MIDI (par exemple « Projekt Control ») et y poser **Projekt Link Control** (instruments). Régler son paramètre **Slot** (1 à 16) : c'est le même nombre que le paramètre *Slot* du nœud Contrôle Ableton.
2. Sur la piste à piloter (un synthé, un effet...), régler l'entrée **MIDI From** sur la piste « Projekt Control », puis dans le second menu choisir **Projekt Link Control** (la sortie du plugin, et non « Pre FX » ou « Post FX » seuls).
3. Régler **Monitor** de cette piste sur **In** (ou armer la piste) pour qu'elle écoute son entrée MIDI.
4. Dans Projekt, ajouter un nœud **Contrôle Ableton**, choisir le même slot et remplir les associations (canal source, type de message, numéro de CC ou de note, canal MIDI, plage, courbe), comme pour la Sortie MIDI. L'état du nœud indique « Plugin Projekt Link Control du slot N connecté » dès que le plugin s'est annoncé.
5. Ce que reçoit la piste : les notes jouent son instrument, les CC, le pitch bend et l'aftertouch vont à ses instruments et plugins (MIDI learn du plugin, par exemple d'un synthé VST). Le mode **MIDI Map** d'Ableton (Ctrl+M) n'écoute que les ports MIDI externes dont **Remote** est actif, pas le MIDI routé entre pistes : pour piloter les paramètres des appareils d'Ableton, passer par un appareil Max for Live qui associe des CC entrants à des paramètres, ou par la Sortie MIDI de Projekt (port virtuel avec Remote). Pour le MIDI learn d'un plugin, le paramètre **Solo** du nœud (numéro d'une association) fait que seule cette association envoie et fait bouger sa valeur ; le remettre à 0 ensuite.

Fonctionnement :

- Le plugin s'annonce à Projekt toutes les 2 s (et tout de suite après un changement de slot) ; Projekt répond et lui envoie ses messages sur le même socket.
- Les messages reçus passent par une file sans verrou et sont placés dans le bloc audio suivant selon leur instant d'arrivée (un bloc de latence, sans gigue). Rien n'est alloué, verrouillé ni lu sur le réseau dans le thread audio.
- **Aucune note bloquée** : si Projekt ne répond plus pendant 5 s, quand le plugin est désactivé, quand son slot change ou quand le nœud est supprimé dans Projekt, toutes les notes tenues sont relâchées (note off puis « All Notes Off », CC 123).
- Les dernières valeurs de CC ne sont pas recopiées dans des paramètres d'affichage : nih-plug n'a pas de paramètre en sortie seule, et un plugin ne peut changer ses propres paramètres que depuis sa fenêtre.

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

## Master : fenêtre du plugin

Le Master ouvre une fenêtre egui (`nih_plug_egui`, OpenGL, environ 420 x 300) :

- **En-tête** : pastille verte (Projekt connecté) ou grise (déconnecté), et nom de la scène en cours.
- **Lancer Projekt** (grisé si connecté) et champ du chemin de Projekt, conservé avec le Set (vide = chemin par défaut).
- **Projecteur plein écran** : bascule (envoie `fullscreen`).
- **Scène** (0 à 16, 0 = inchangée), **Noir** et **Capture** : widgets liés aux paramètres nih-plug, donc automatisables et reflétant l'automation. L'état de capture reçu de Projekt s'affiche à côté (désarmée, armée, enregistre).
- **Export** : format (4K 60 par défaut, 1440p 60, 1080p 60), **Exporter le clip**, barre d'avancement, **Annuler**, et le dernier message de Projekt (fichier exporté ou erreur). Exporter demande que Projekt soit connecté.

La fenêtre lit l'état partagé et appelle `MasterApi` ; `process()` n'y touche pas. Sous Wine, elle s'ouvre comme sous Windows (OpenGL via `opengl32.dll`, DLL système).

## Réseau

- Destination : `127.0.0.1`, port **47810** par défaut.
- Pour changer de port, définir la variable d'environnement `PROJEKT_LINK_PORT` avant de lancer l'hôte (elle est lue au chargement du plugin) ; le même réglage doit être appliqué à Projekt.
- Cadences : transport et niveau environ 60 fois par seconde, présence (`hello`) toutes les 2 s. Le Master reçoit aussi `/projekt/status` sur le même socket, et Control les messages `/projekt/control/...` (contrat, version 5).
- Rien n'est alloué, verrouillé ni envoyé sur le réseau dans le thread audio : le plugin pousse les événements dans une file sans verrou, un thread dédié les envoie.

## Compilation

Prérequis : Rust avec la cible `x86_64-pc-windows-gnu` et mingw-w64 (`x86_64-w64-mingw32-gcc`).

```sh
./build-windows.sh
```

Le script compile la DLL avec libgcc, winpthread et le runtime C liés statiquement, assemble `dist/Projekt Link.vst3/Contents/x86_64-win/Projekt Link.vst3`, puis vérifie avec `x86_64-w64-mingw32-objdump -p` que la DLL n'importe que des DLL système Windows.

Organisation :

- `src/` : crate `projekt-link-core`, sans dépendance externe (encodage et décodage OSC, file sans verrou, thread d'envoi et de réception UDP, cadences et seuils, état de Projekt, lancement, réception et lecture des messages de Control dans `control.rs`). C'est lui que teste `cargo test`.
- `plugin/` : crate `projekt_link` (nih-plug) avec les quatre plugins, exportés ensemble par `nih_export_vst3!`.

```sh
cargo test
```
