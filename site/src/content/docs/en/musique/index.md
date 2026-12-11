---
title: Sound and Ableton
description: Make your visuals react to music, choose what Projekt listens to, and connect it to Ableton Live.
sidebar:
  order: 0
---

Projekt can "listen" to music and use it to animate your visuals: a kick makes the screen flash, the bass makes a shape swell, the treble makes the grain sparkle. This section explains how.

## Where to start

| I want to... | Page |
| --- | --- |
| Make the picture move with the music | [Make the picture react to sound](./reagir-au-son/) |
| Choose what Projekt listens to (output, microphone, file) | [Choose what Projekt listens to](./choisir-le-son/) |
| Analyze music that plays through an external sound card | [External sound card](./carte-son-externe/) |
| Play an audio file with BPM, beats and position | [Audio Player](./lecteur-audio/) |
| Drive the picture from Ableton Live | [Ableton Live with Projekt Link](./ableton-link/) |
| Drive the picture with a MIDI controller or an OSC app | [MIDI and OSC controllers](./controleurs-midi-et-osc/) |

## Which node for which need

| Need | Node |
| --- | --- |
| Analyze the sound played by the computer, a specific output or a microphone | `audio.analysis`, Device source |
| Analyze a file, with or without sound | `audio.analysis`, File source |
| Play a file with position, BPM and beats | `audio.player` |
| Receive the tempo, notes, macros and level from Ableton | `ableton.transport`, `ableton.notes`, `ableton.macros`, `ableton.level`, `ableton.presence` |
