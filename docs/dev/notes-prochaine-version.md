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

## Documentation

- Nouvelle page **Jouer en live** (FR et EN) : apprentissage MIDI, panneaux, vue de performance, déroulé d'un concert.
- La page **Presets et cues** renvoie vers cette page.
- Pour la barre latérale, la page s'affiche dans le groupe « Bien démarrer ». La ranger dans le groupe « Spectacle, pilotage et 3D » demande d'ajouter `guide/jouer-en-live` dans `site/astro.config.mjs`.
