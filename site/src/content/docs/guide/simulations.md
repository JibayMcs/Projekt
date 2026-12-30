---
title: Simulations
description: "Fumée et encre avec le nœud Fluide, motifs vivants avec le nœud Réaction-diffusion : ports, réglages, recettes."
sidebar:
  order: 31
  hidden: true
---

Deux nœuds de texture calculent une simulation sur la carte graphique. Leur état se construit d'une image à l'autre : en export et avec `--snapshot`, Projekt les préchauffe, et un même projet donne la même image d'un rendu à l'autre.

## Fluide (`texture.fluid`)

De l'encre et de la fumée qui s'écoulent et tourbillonnent. Sans rien relier, trois jets colorés tournent : le nœud n'est jamais noir.

| Port | Rôle |
|---|---|
| `emission` | couleur injectée, selon sa luminosité ; elle chauffe aussi le fluide |
| `velocity` (entrée) | champ de vitesse qui entraîne le fluide, par exemple un **Flux optique** |
| `obstacles` | masque : le blanc est solide |
| `output` | l'encre, à la résolution de sortie |
| `velocity` (sortie) | le champ de vitesse, au format choisi |

Réglages utiles : **Résolution de simulation** (demi-résolution par défaut), **Itérations de pression**, **Tourbillon**, **Viscosité**, **Dissipation de la vitesse** et **de la couleur**, **Débit d'injection**, **Flottabilité** (la chaleur monte), **Gravité**, **Bords** (Fermés, Ouverts, En boucle) et **Remise à zéro**.

**Exemple : fumée pilotée par une caméra.** Reliez une **Caméra** à un **Flux optique**, et sa sortie `flow` à `velocity` du Fluide. Choisissez le même format des deux côtés, avec l'échelle des vecteurs « Par image à 60 i/s » dans le Flux optique : vos gestes brassent la fumée.

Le champ de vitesse produit sert ailleurs : format **Déplacement** vers le nœud Déplacement (montez le **Gain du champ de vitesse** pour un effet visible), **Datamosh** vers l'entrée `motion` d'un Datamosh, **uv par seconde** vers des particules.

Un relais relié à une sortie secondaire montre la sortie principale : pour voir le champ à l'écran, passez-le par un nœud image (**Niveaux**, **Shader**...).

À 1920 x 1080 et 60 images par seconde, la demi-résolution coûte environ 3,5 ms par image sur une RTX 4070 portable, la pleine résolution environ 12 ms. Sous 15 images par seconde, la simulation ralentit.

## Réaction-diffusion (`texture.reaction_diffusion`)

Des motifs vivants (modèle de Gray-Scott) : corail, taches, labyrinthe, vagues, cellules qui se divisent.

| Port | Rôle |
|---|---|
| `seed` | sème le motif là où l'image est claire |
| `modulation` | rouge : feed, vert : kill ; 0,5 ne change rien |
| `output` | deux couleurs, ou la sortie brute pour une **Colorisation** |

Le **Préréglage** choisit le motif (**Personnalisé** laisse régler **Feed** et **Kill**). En changer transforme le motif en direct, sans repartir de zéro. **Vitesse** va de 0 à 4, **Échelle de simulation** grossit les motifs quand on la diminue, **Bords** boucle ou ferme la grille, **Graine** et **Remise à zéro** redémarrent.

**Exemple : un texte qui pousse.** Reliez un nœud **Texte** à `seed` et choisissez **Corail** : le motif naît dans les lettres puis envahit l'image. Une image en niveaux de gris sur `modulation` change le motif selon la zone.
