---
title: Faire réagir l'image au son
description: Le nœud Analyse audio, ses canaux (basses, mediums, aigus, niveau, attaques) et le lissage.
sidebar:
  order: 1
---

Le nœud **Analyse audio** (`audio.analysis`, catégorie Canaux) écoute un son et le transforme en nombres que vous pouvez brancher sur n'importe quel paramètre : la taille d'une forme, la couleur, l'intensité d'un flou...

## Les sept canaux

| Canal | Ce qu'il mesure | Pour quoi faire |
| --- | --- | --- |
| `bass` | l'énergie des graves | faire gonfler, zoomer, pulser |
| `mids` | l'énergie des médiums | ondulations, déformations |
| `treble` | l'énergie des aigus | grain, scintillement |
| `level` | le volume global | luminosité générale |
| `bass_attack` | une impulsion à chaque coup dans les graves (kick) | flash, à-coup de zoom |
| `mids_attack` | une impulsion à chaque coup dans les médiums (caisse claire) | décalage, tranches |
| `treble_attack` | une impulsion à chaque coup dans les aigus (charleston) | scintillement, aberration |

Les canaux de bande (`bass`, `mids`, `treble`) et `level` sont continus : ils montent et descendent avec la musique. Les `attaque_*` sont des **impulsions** : elles valent presque zéro puis sautent à chaque coup avant de retomber d'elles-mêmes. Elles sont parfaites pour les à-coups.

## Réglages du nœud

| Réglage | Rôle |
| --- | --- |
| `gain` | amplifie le résultat (de 0 à 8). Utile si la musique est jouée doucement. |
| `smoothing` | adoucit les mouvements (de 0 à 0,99). |
| `device` | ce qui est écouté, voir [Choisir ce que Projekt écoute](../choisir-le-son/). |
| `source` | Périphérique (par défaut) ou Fichier. |

Le gain et le lissage s'appliquent aux bandes et au niveau. Les attaques gardent leur forme d'impulsion.

### Bien régler le lissage

- **0** : le canal suit la musique à l'image près. Très nerveux.
- **Autour de 0,35** : réactif mais sans tremblement. Un bon point de départ pour les basses.
- **Autour de 0,985** : très lent. Idéal pour suivre « l'énergie » d'un morceau sur toute sa durée (une montée progressive).

Astuce : posez **deux** nœuds Analyse audio sur la même source, un nerveux pour les à-coups et un très lissé pour la montée.

## Premier essai pas à pas

1. Ajoutez un nœud **Analyse audio** au graphe.
2. Dans son panneau, la liste **Son à analyser** est réglée sur `sortie système` : Projekt écoute ce que joue votre machine.
3. Lancez une musique. Le **vumètre** du panneau doit bouger.
4. Ajoutez un nœud qui produit une image (une couleur, une forme, un shader) et reliez-le à une **Sortie écran**.
5. Sur le paramètre à animer (par exemple la luminosité), cliquez sur l'icône de lien au bout de sa ligne (**Lier à un canal**), choisissez le nœud d'analyse et le canal `bass_attack`.
6. Réglez l'**échelle** (l'amplitude du mouvement) et le **décalage** (la valeur de repos). Le paramètre affiche « Modulé » tant qu'il est lié ; **Délier** le libère.

La valeur du paramètre devient : canal x échelle + décalage.

## Exemples d'idées

- Un flash sur chaque kick : `bass_attack` sur la luminosité, échelle 1.
- Une forme qui respire : `bass` lissé sur la taille.
- Un grain qui scintille : `treble` sur la quantité de bruit.
- Une image qui s'ouvre au fil du morceau : un second nœud à `smoothing` 0,985, canal `level`.

Si vous voulez voir les valeurs en direct, un assistant branché sur le [serveur MCP](../../ia/) peut les lire avec `get_channels`.

## Pas de son, pas de mouvement

Sans musique, tous les canaux valent 0. Pour juger un rendu « au plus fort », remplacez temporairement la modulation par une valeur fixe, regardez le résultat, puis remettez la liaison.

Si le vumètre ne bouge pas alors que la musique joue, voir [le dépannage](../choisir-le-son/#le-vumètre-ne-bouge-pas).
