---
title: Son et Ableton
description: Faire réagir vos images à la musique, choisir ce que Projekt écoute et le relier à Ableton Live.
sidebar:
  order: 0
---

Projekt sait « écouter » la musique et s'en servir pour animer vos images : un kick fait flasher l'écran, les basses gonflent une forme, les aigus font scintiller le grain. Cette section explique comment.

## Par où commencer

| Je veux... | Page |
| --- | --- |
| Que l'image bouge avec la musique | [Faire réagir l'image au son](./reagir-au-son/) |
| Choisir ce que Projekt écoute (sortie, micro, fichier) | [Choisir ce que Projekt écoute](./choisir-le-son/) |
| Analyser une musique qui sort par une carte son externe | [Carte son externe](./carte-son-externe/) |
| Lire un fichier audio avec bpm, temps et position | [Lecteur audio](./lecteur-audio/) |
| Piloter l'image depuis Ableton Live | [Ableton Live avec Projekt Link](./ableton-link/) |
| Piloter l'image avec un contrôleur MIDI ou une application OSC | [Contrôleurs MIDI et OSC](./controleurs-midi-et-osc/) |

## Quel nœud pour quel besoin

| Besoin | Nœud |
| --- | --- |
| Analyser le son joué par la machine, une sortie précise ou un micro | `audio.analysis`, source Périphérique |
| Analyser un fichier, avec ou sans son | `audio.analysis`, source Fichier |
| Lire un fichier avec position, bpm et temps | `audio.player` |
| Recevoir le tempo, les notes, les macros et le niveau d'Ableton | `ableton.transport`, `ableton.notes`, `ableton.macros`, `ableton.level`, `ableton.presence` |
