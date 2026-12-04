# Projekt Link - protocole Ableton (ou tout DAW) vers Projekt

Le plugin VST3 **Projekt Link**, posé sur des pistes d'Ableton, envoie en temps réel à Projekt
les notes, des macros automatisables, le niveau audio de la piste et la position du transport.
Projekt s'en sert comme sources de modulation.

## Transport réseau

- **OSC 1.0 sur UDP**, un message par datagramme (pas de bundles).
- Destination par défaut : `127.0.0.1:47810` (Projekt et le DAW sur la même machine).
  Port de réception modifiable côté Projekt avec la variable `PROJEKT_LINK_PORT`.
- Les arguments sont des `i` (int32 big-endian) et des `f` (float32 big-endian), chaînes `s` alignées sur 4 octets.
- Rien n'est envoyé depuis le thread audio : le plugin pousse les événements dans une file sans verrou,
  un thread réseau les envoie.

## Identification

Chaque instance du plugin a un paramètre **Slot** (entier 1 à 16), réglé par l'utilisateur :
c'est l'identité de la piste côté Projekt (Projekt permet de nommer les slots : « Kick », « Basse »...).
Deux instances peuvent partager un slot (leurs messages se mélangent).

## Messages

| Adresse | Arguments | Quand |
|---|---|---|
| `/projekt/hello` | `i slot`, `s kind` (`"notes"` ou `"fx"`), `s version` | au chargement, puis toutes les 2 s (présence) |
| `/projekt/note` | `i slot`, `i note` (0-127), `f velocity` (0-1, **0 = note off**), `i channel` (1-16) | à chaque note on / off |
| `/projekt/macro` | `i slot`, `i index` (1-8), `f value` (0-1) | à chaque changement (seuil 0.001), et toutes les 500 ms pour resynchroniser |
| `/projekt/level` | `i slot`, `f rms`, `f peak` (0-1, linéaire) | ~60 fois par seconde, plugin `fx` seulement |
| `/projekt/transport` | `i playing` (0/1), `f bpm`, `f beats` (position en noires depuis le début), `i num`, `i den` (signature) | ~60 fois par seconde, et à chaque start/stop |
| `/projekt/analysis` | `i slot`, `f bass`, `f mids`, `f treble`, `f level`, `f bass_attack`, `f mids_attack`, `f treble_attack` (0-1) | ~60 fois par seconde, plugin `fx` avec le paramètre « Analyse audio » actif (version 4, voir plus bas) |

## Deux plugins dans le même binaire

Ableton ne transmet pas le MIDI aux effets audio VST. Le binaire `Projekt Link.vst3` contient donc deux plugins :

- **Projekt Link Notes** (instrument) : reçoit les notes, sort du silence. Sur une piste MIDI, le mettre en
  parallèle du synthé dans un **Instrument Rack** (deux chaînes), ou sur une piste MIDI dédiée dont l'entrée
  « MIDI From » est la piste à suivre.
- **Projekt Link FX** (effet audio) : laisse passer le son, envoie le niveau de la piste.

Les deux ont le paramètre Slot, 8 macros automatisables (`Macro 1`..`Macro 8`, 0-1) et envoient le transport.

## Côté Projekt

Sources de modulation ajoutées (champ `source` d'une modulation), avec le champ `slot` :

| Source | Valeur | Champs utilisés |
|---|---|---|
| `link.macro` | valeur de la macro | `slot`, `index` |
| `link.level` | niveau RMS de la piste (normalisé) | `slot` |
| `link.note` | enveloppe : monte en `attack` s, tient tant que la note est tenue, redescend en `release` s, multipliée par la vélocité | `slot`, `note` (-1 = toutes), `attack`, `release` |
| `link.hit` | 1 à chaque note on (vélocité), puis décroît en `release` s, même si la note est tenue | `slot`, `note`, `release` |
| `link.beat` | phase dans le temps (0 → 1 à chaque noire) | - |
| `link.bar` | phase dans la mesure | - |
| `link.pulse` | 1 à chaque temps, puis décroît en `release` s | `release` |
| `link.position` | position absolue du transport en temps (valeur brute, non normalisée), extrapolée | - |

Le transport est extrapolé entre deux messages (position + temps écoulé × bpm / 60) pour rester fluide.

## Version 2 : pilotage, capture et export du clip

Ajouts rétrocompatibles : les plugins Notes et FX et leurs messages ne changent pas.

### Troisième plugin : Projekt Link Master

Effet audio stéréo, à poser **une seule fois, sur la piste Master** d'Ableton. Il laisse passer le son et :

- envoie le son du master à Projekt pendant une capture (messages `/projekt/audio`) ;
- porte les commandes automatisables (scène, noir) ;
- a une **fenêtre** (interface du plugin) : état de la connexion, scène en cours, boutons, avancement de l'export ;
- peut **lancer Projekt** s'il n'est pas démarré.

Paramètres (automatisables dans l'arrangement) :

| Paramètre | Valeurs | Effet |
|---|---|---|
| `Scène` | entier 0 à 16 | 0 = ne rien changer ; n = charger la scène n de la table des scènes de Projekt (envoyé à chaque changement) |
| `Noir` | 0 à 1 | fondu au noir de la sortie (0 = image normale, 1 = noir total), envoyé à chaque changement (seuil 0.001) et toutes les 500 ms |
| `Capture` | interrupteur | armé : Projekt enregistre tout tant que le transport joue (voir plus bas) |

Le paramètre `Capture` n'est envoyé qu'à un vrai changement : au premier bloc, le plugin ne connaît pas l'état armé de la console et ne l'envoie pas (une capture armée dans la console n'est pas désarmée au chargement).

Le Master envoie aussi `hello` (kind `"master"`), `transport` et ses macros comme les autres plugins (paramètre Slot conservé, défaut 16).

### Nouveaux types OSC

`d` (float64 big-endian), `h` (int64 big-endian) et `b` (blob : int32 taille, octets, complété à 4) s'ajoutent à `i`, `f`, `s`.

### Messages plugin vers Projekt

| Adresse | Arguments | Quand |
|---|---|---|
| `/projekt/control` | `s action`, puis selon l'action | à chaque action de l'utilisateur ou changement de paramètre |
| `/projekt/audio` | `h samplePos` (position du bloc en échantillons depuis le temps 0 du morceau, d'après l'hôte), `d beats` (position du bloc en temps), `i sampleRate`, `i channels` (2), `b pcm` (int16 little-endian entrelacé, 256 à 1024 trames, moins pour le dernier bloc avant un saut de lecture ou un arrêt du transport) | pendant une capture seulement, en continu tant que le transport joue |

Actions de `/projekt/control` :

| Action | Arguments suivants | Effet dans Projekt |
|---|---|---|
| `scene` | `i n` (1-16) | charge la scène n de la table des scènes |
| `black` | `f v` (0-1) | fondu au noir de la sortie projecteur (réglage de séance, non enregistré dans la scène) |
| `fullscreen` | `i on` (0/1) | ouvre ou ferme la sortie projecteur en plein écran sur l'écran choisi |
| `capture` | `i on` (0/1) | arme ou désarme la capture |
| `export` | `i width`, `i height`, `i fps` (défaut 3840, 2160, 60) | rend la dernière capture en clip MP4 |
| `export_cancel` | - | arrête l'export en cours |

### Messages Projekt vers plugin

Projekt répond à l'adresse et au port **source** du dernier `hello` de kind `"master"` (le plugin lit sur le même socket UDP que celui qui envoie).

| Adresse | Arguments | Quand |
|---|---|---|
| `/projekt/status` | `i connected` (1), `s scene` (nom), `i capture` (0 désarmée, 1 armée, 2 enregistre), `f exportProgress` (-1 aucun, 0 à 1 en cours), `s message` (dernier état lisible : fichier exporté, erreur...) | en réponse à chaque `hello` du master, et à chaque changement d'état |

Le plugin considère Projekt déconnecté sans `status` depuis 5 s.

### Capture

Armée, la capture démarre au premier `transport` en lecture et s'arrête à l'arrêt du transport. Elle est écrite dans `<données de Projekt>/captures/<date-heure>/` :

- `audio.wav` : le son du master (PCM 16 bits, cadence et canaux reçus), placé selon `samplePos` (silence si un bloc manque) ;
- `events.jsonl` : chaque message OSC reçu (toutes sources), avec `t` = temps en secondes sur l'horloge audio de la capture ;
- `capture.json` : métadonnées (début en échantillons et en temps, tempo, durée, scène utilisée, version).

L'horloge de référence est celle de l'audio : `t = (samplePos - samplePosDébut) / sampleRate`. Les événements reçus entre deux blocs audio reçoivent le temps extrapolé depuis le dernier bloc.

### Export hors ligne

Le clip est calculé image par image à partir de la capture : pour l'image i, `t = i / fps`, l'état Ableton est reconstitué en rejouant `events.jsonl` jusqu'à `t`, l'horloge des effets vaut `t`, et l'image est rendue comme la sortie projecteur **sans calage** (pas de déformation ni de masques noirs), sur fond noir. Les images et `audio.wav` sont assemblés par ffmpeg en MP4 (H.264, NVENC si disponible sinon libx264, AAC 320 kb/s, `+faststart`), dans le dossier Vidéos de l'utilisateur.

## Version 3 : côté Projekt (crate `projekt-link`)

La crate `crates/projekt-link` reçoit ce protocole. Elle réutilise le décodage OSC de `projekt-link-core` (`plugins/projekt-link`, par dépendance de chemin : `osc::decode_incoming`).

- `LinkHandle::start()` lance un thread dédié qui écoute en UDP sur `127.0.0.1:47810` (`PROJEKT_LINK_PORT` pour changer le port) et tient l'état Ableton.
- `handle.snapshot()` renvoie une copie de l'état (verrou tenu le temps de la copie), à lire une fois par image sans bloquer le rendu. L'instantané donne, par slot 1..16 : notes tenues, dernières attaques horodatées, 8 macros, niveau rms / peak, présence (`hello` de moins de 5 s) et kind ; et le transport (playing, bpm, beats, signature) extrapolé à l'instant de l'instantané.
- Fonctions d'enveloppe de l'instantané : `note(slot, note, attack, release)` (`note` -1 = toutes), `hit(slot, note, release)`, `beat()`, `bar()`, `pulse(release)`, `position()`.
- `handle.drain_controls()` vide la file des commandes du Master (`scene`, `black`, `fullscreen`, `capture`, `export`, `export_cancel`) ; l'application l'appelle à chaque image.
- `handle.set_status(StatusInfo { scene, capture, export_progress, message })` (ou `set_status_parts`) fournit l'état renvoyé en `/projekt/status` à la source du dernier `hello` de kind `master`, à chaque `hello` du master et à chaque changement. `capture` reste à 0 et `export_progress` à -1 tant que l'application ne les fournit pas.

Pour tester sans Ableton : `cargo run -p projekt-link --bin projekt-link-sim [secondes]` envoie un transport à 120 bpm, une note par temps sur le slot 1, ses 8 macros, un niveau et une analyse par bandes sur le slot 2.

## Version 4 : analyse audio dans le plugin (`/projekt/analysis`)

Avec un pilote **ASIO** (cas courant d'une carte son externe comme la Behringer UMC404HD), Ableton
envoie le son directement à la carte, sans passer par le mélangeur de Windows : la capture en
loopback de Projekt (`audio.analysis` sur `sortie : ...`) ne l'entend jamais. L'analyse se fait donc
**dans le plugin**, sur le son de la piste, et passe par Projekt Link.

Ajout rétrocompatible : un ancien Projekt ignore l'adresse inconnue `/projekt/analysis`, un ancien
plugin n'envoie simplement pas ce message (le nœud reste en attente, les autres messages ne changent pas).

| Adresse | Arguments | Quand |
|---|---|---|
| `/projekt/analysis` | `i slot`, `f bass`, `f mids`, `f treble`, `f level`, `f bass_attack`, `f mids_attack`, `f treble_attack` (étiquette `,ifffffff`) | ~60 fois par seconde, plugin FX seulement, paramètre « Analyse audio » actif |

- **Même algorithme que l'analyse locale** : le code est celui de la crate `crates/projekt-dsp`
  (FFT de 1024 échantillons, fenêtre de Hann, une mesure tous les 256 échantillons ; bandes 20-250 Hz,
  250-2500 Hz et 2500-16000 Hz avec gain automatique ; niveau RMS ; attaques par flux spectral à seuil
  adaptatif), utilisée aussi par `projekt-audio`. Le plugin analyse le son de la piste **après
  traitement**, à l'endroit où il est posé (comme `/projekt/level`), moyenné en mono.
- **Sans lissage côté plugin** : chaque message porte la dernière mesure telle quelle. Le lissage et
  le gain restent des paramètres du nœud `audio.analysis` dans Projekt.
- Toutes les valeurs sont dans 0-1 (Projekt ramène dans cet intervalle une valeur hors bornes). Les
  attaques valent 1 à l'attaque puis décroissent (constante de temps 0,15 s).
- L'analyse tourne dans le fil audio du plugin, sur des tampons alloués à l'initialisation (aucune
  allocation ni verrou ensuite) ; l'envoi passe par la même file sans verrou que les autres messages.
- Paramètre du plugin FX **« Analyse audio »** (interrupteur, actif par défaut) : éteint, ni analyse ni message.
- Un récepteur doit accepter des arguments supplémentaires après les sept valeurs (extension future).

Côté Projekt (`crates/projekt-link`), l'instantané garde la dernière analyse de chaque slot et son
instant de réception : `snapshot.analysis(slot)` renvoie les sept valeurs, bandes et niveau tenus,
attaques extrapolées (décroissance continue entre deux messages), ou rien si la dernière analyse
date de plus d'une seconde (`ANALYSIS_TIMEOUT`). Le nœud `audio.analysis` s'en sert avec sa source
**« Ableton (Projekt Link) »** (`source` = 2) et son paramètre `slot` (voir `docs/audio-v3.md`).

## Version 5 : Projekt pilote Ableton (Projekt Link Control)

Sens inverse : Projekt envoie des valeurs à Ableton, jouées en MIDI par un quatrième plugin,
**Projekt Link Control**, sans port MIDI virtuel (ni loopMIDI). Ajout rétrocompatible :

- un ancien Projekt ignore l'adresse inconnue `/projekt/control/hello` (le plugin reste
  simplement déconnecté) ;
- un ancien plugin n'envoie pas ce `hello` : Projekt ne lui envoie rien ;
- les messages des versions 1 à 4 ne changent pas. Les adresses `/projekt/control/...` sont
  distinctes de `/projekt/control` (commandes du Master, version 2).

### Quatrième plugin : Projekt Link Control

Instrument VST3 avec **sortie MIDI** (contrôleurs, notes, pitch bend, aftertouch, program change),
qui sort du silence en stéréo. Un seul paramètre, **Slot** (1 à 16, défaut 1). Les slots des
plugins Control forment une table à part : un plugin Control ne rend pas son slot « présent »
pour les sources `link.*` ni pour le nœud `ableton.presence`.

### Messages

Toutes les valeurs sont des `i` (int32 big-endian). Les canaux MIDI vont de 1 à 16 sur le réseau.

| Sens | Adresse | Arguments | Quand |
|---|---|---|---|
| plugin vers Projekt | `/projekt/control/hello` | `i slot`, `s version` | au chargement, toutes les 2 s, et tout de suite après un changement de slot |
| Projekt vers plugin | `/projekt/control/ack` | `i slot` | en réponse à chaque `hello` |
| Projekt vers plugin | `/projekt/control/cc` | `i slot`, `i channel` (1-16), `i controller` (0-127), `i value` (0-127) | à chaque valeur à envoyer |
| Projekt vers plugin | `/projekt/control/note` | `i slot`, `i channel`, `i note` (0-127), `i velocity` (0-127, **0 = note off**) | à chaque note on / off |
| Projekt vers plugin | `/projekt/control/bend` | `i slot`, `i channel`, `i value` (0-16383, 8192 = centre) | pitch bend |
| Projekt vers plugin | `/projekt/control/pressure` | `i slot`, `i channel`, `i value` (0-127) | aftertouch de canal |
| Projekt vers plugin | `/projekt/control/program` | `i slot`, `i channel`, `i program` (0-127) | program change |
| Projekt vers plugin | `/projekt/control/panic` | `i slot` | relâcher toutes les notes tenues (changement de slot, nœud supprimé) |

- Projekt envoie à l'adresse et au port **source** du dernier `hello` du slot (le plugin lit sur
  le socket UDP qui envoie le `hello`). Les messages d'un autre slot que celui du plugin sont
  ignorés, ainsi que les valeurs hors bornes. Un récepteur doit accepter des arguments
  supplémentaires en fin de message (extension future).
- Côté Projekt, un plugin Control est **connecté** si son dernier `hello` date de moins de 5 s.
  Un plugin qui change de slot garde son adresse : il est retiré de son ancien slot.
- Côté plugin, Projekt est **présent** si un message (dont `ack`) est arrivé il y a moins de 5 s.
  Sinon, et quand l'hôte désactive le plugin, toutes les notes tenues sont relâchées (note off,
  puis « All Notes Off », CC 123, sur chaque canal qui avait une note).

### Temps réel dans le plugin

Un fil réseau reçoit les messages, les horodate et les pousse dans une file sans verrou
préallouée (1024 messages). Dans `process()`, le plugin les vide et les place dans le bloc selon
leur instant d'arrivée dans l'intervalle du bloc précédent (un bloc de latence, sans gigue). Ni
allocation, ni verrou, ni réseau dans le fil audio. Les notes tenues sont suivies dans un champ de
bits fixe (16 canaux de 128 notes).

### Côté Projekt (crate `projekt-link`)

- `LinkHandle::control()` (et `snapshot.control()`, présent dans chaque instantané) renvoie un
  `ControlSender` clonable : table des plugins Control par slot (`connected(slot)`,
  `connected_at(slot, instant)`, `endpoint_at`, `connected_slots_at`) et
  `send(slot, &[ControlMessage])`, qui n'attend jamais : socket UDP non bloquant, un datagramme
  que le système ne prend pas tout de suite est perdu. `snapshot.control_connected(slot)` vaut
  vrai si le plugin s'est annoncé moins de 5 s avant l'instantané.
- Sans récepteur (mode sans interface, tests), `snapshot.control()` vaut `None`.

### Nœud `ableton.control` (« Contrôle Ableton »)

Catégorie Ableton. Entrée `input` (canaux, optionnelle) recopiée telle quelle sur la sortie.
Paramètres : `slot`, puis les mêmes que `channels.midi_out` sans le port (`solo`, `max_rate`,
`deadband`, `note_length` et les 16 associations `m<n>_*`, même logique, voir
`crates/projekt-engine/src/midi_map.rs`). L'état du nœud dit si le plugin du slot est connecté.

- Tant que le plugin du slot est absent, rien n'avance ; à sa connexion, toutes les valeurs sont
  renvoyées.
- Changement de slot ou nœud supprimé : note off des notes tenues, « All Notes Off », puis `panic`.
- Sans Projekt Link (mode sans interface, port occupé) ou en rendu hors ligne, le nœud est inerte
  et le signale.
