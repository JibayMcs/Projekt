# Notes de la prochaine version

Nouveautés du live à reprendre dans le changelog et dans la documentation utilisateur.

## Pilotage MIDI

- **MIDI Learn** : clic droit sur un réglage, puis **Apprendre MIDI** ; le prochain contrôle reçu est lié au réglage. Un nœud `channels.midi_in` est créé (ou réutilisé pour le même appareil). **Oublier MIDI** retire le lien. Un seul Ctrl+Z annule l'apprentissage. Échap annule l'attente.
- Les réglages qui ne se lient pas à un seul contrôle (pad XY, booléen, composante de vecteur) ont l'entrée désactivée.

## Panneaux de contrôle

- Fenêtre **Vue, Panneaux** : des panneaux de widgets (faders, faders horizontaux, potards, boutons momentanés, interrupteurs, pads XY, pads de presets, GO et cue précédent, texte).
- Mode édition pour construire (ajouter, glisser, redimensionner, supprimer) ; mode jeu pour jouer.
- Déclencheurs MIDI des pads de presets, GO et cue précédent : clic droit, **Apprendre MIDI**, anti-rebond de 250 ms, lié à l'appareil.

## Vue de performance (F10)

- Remplace l'éditeur dans la fenêtre principale : aperçu d'une sortie, grille de presets (touches 1 à 9), cues courant et suivant avec GO et Retour (Espace et Retour arrière), Master noir (touche B, fondu réglable de 0 à 20 s, ou coupe), panneaux en mode jeu.
- Verrou : le graphe ne se modifie pas pendant la vue, et les panneaux restent en mode jeu (cadenas dans l'en-tête).
- Les indicateurs de l'en-tête : lumière MIDI, cadence de sortie, coût GPU.

## Mapping et projection

- **Mode mapping** sur la fenêtre de sortie : touche M dans la fenêtre, ou bouton du panneau de visualisation. Cible les nœuds de calage en amont de la sortie : Coin 4 points, Grille de déformation, Masque dessiné, Fondu de bord. Tab change de cible.
- Calage à la souris et au clavier : glisser les points, sélection par clic, Maj ou rectangle, flèches (un pixel de sortie, Maj pour un dixième), annulation Ctrl+Z pendant le mode. Échap ou M quitte le mode.
- Masque dessiné : double-clic sur un trait pour ajouter un point, clic droit ou Suppr pour retirer un point (trois points au minimum).
- Touche G : mire à la place de l'image, sans effet sur le projet ni sur le rendu.
- Les poignées ne vont pas dans le rendu : ni NDI, ni Spout, ni export.
- Bannière d'avertissement quand un nœud qui déforme l'image se trouve entre la cible et la sortie : le calage serait décalé.
- **Assistant multi-projecteurs** (clic droit sur une texture) : de 2 à 8 projecteurs, disposition horizontale ou verticale, recouvrement de 0 à 0,5, écran de chaque projecteur. Crée en une annulation un composant « Projecteurs » : par projecteur, Découpe, Fondu, Calage et Sortie écran.
- Nœud **Fondu de bord** : largeurs sur les quatre bords, courbe, gamma du projecteur, relèvement du noir et affichage des zones.
- Nœud **Masque dessiné** : contour de points, lissage polygone ou courbe, adoucissement du bord, inversion, opacité ; sans entrée, la sortie est le masque seul.
- Nœud **Grille de déformation** : grille de 2 à 17 colonnes et lignes, interpolation linéaire ou lisse, finesse du maillage.

## Documentation

- Nouvelle page **Jouer en live** (FR et EN) : apprentissage MIDI, panneaux, vue de performance, déroulé d'un concert.
- La page **Presets et cues** renvoie vers cette page.
- Page **Projection** (FR et EN) réécrite en guide du vidéo-mapping : les quatre nœuds de calage, le mode mapping avec ses touches, l'assistant multi-projecteurs et les conseils de calage.
- Pour la barre latérale, la page s'affiche dans le groupe « Bien démarrer ». La ranger dans le groupe « Spectacle, pilotage et 3D » demande d'ajouter `guide/jouer-en-live` dans `site/astro.config.mjs`.
