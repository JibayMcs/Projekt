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
