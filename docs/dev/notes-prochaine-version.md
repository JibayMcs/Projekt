# Notes de la prochaine version

Nouveautés du live à reprendre dans le changelog et dans la documentation utilisateur.

## Pilotage MIDI

- **MIDI Learn** : clic droit sur l'icône de lien au bout de la ligne d'un réglage (ou bas du menu de cette icône), puis **Apprendre MIDI** ; le prochain contrôle reçu est lié au réglage. Un nœud `channels.midi_in` est créé (ou réutilisé pour le même appareil). **Oublier MIDI** retire le lien. Un seul Ctrl+Z annule l'apprentissage. Échap annule l'attente.
- Les réglages qui ne se lient pas à un seul contrôle (pad XY, booléen, composante de vecteur) ont l'entrée désactivée.

## Panneaux de contrôle

- Fenêtre **Vue, Panneaux** : des panneaux de widgets (faders, faders horizontaux, potards, boutons momentanés, interrupteurs, pads XY, pads de presets, GO et cue précédent, texte).
- Mode édition pour construire (ajouter, glisser, redimensionner, supprimer) ; mode jeu pour jouer.
- Déclencheurs MIDI des pads de presets, GO et cue précédent : clic droit, **Apprendre MIDI**, anti-rebond de 250 ms, lié à l'appareil.

## Vue de performance (F10)

- Panneaux d'abord : la vue remplace l'éditeur dans la fenêtre principale et met les panneaux de contrôle au premier plan, en mode jeu, sur toute la zone sous la barre (un bouton par panneau quand il y en a plusieurs).
- Barre du haut, sur une seule ligne : cadenas, cue courante et suivante avec la barre de fondu, Retour et GO, bloc Master (Noir en fondu, Coupe, durée de 0 à 20 s, 2 s par défaut), liste Sortie (seulement avec plusieurs sorties), bouton de sortie, plein écran, bouton qui replie l'aperçu, puis les indicateurs : lumière MIDI, état d'Ableton, coût GPU, cadence de sortie.
- Aperçu : colonne à gauche de la sortie choisie, 30 % de la largeur par défaut, réglable par la poignée de 15 % à 60 %, repliable. Le noir le voile.
- Panneau de jeu proposé : quand le projet n'a aucun panneau, la vue le dit en une phrase et propose « Créer un panneau de jeu » (un pad par preset, quatre par ligne, puis Retour et GO s'il y a des cues ; en une seule étape d'annulation). Sans preset ni cue, elle affiche un texte d'aide.
- Raccourcis : Espace (GO), Retour arrière (cue précédente), 1 à 9 (presets dans l'ordre du projet), B (noir en fondu), F10 (retour à l'éditeur). Ni Ctrl, ni Maj, ni Alt, ni pendant la saisie dans un champ. Marchent aussi quand une fenêtre de sortie a le focus.
- Verrou inchangé : la structure du graphe est verrouillée (refus avec message : ajouter, supprimer, couper, coller, grouper, annuler, rétablir, résolution, importer, assistant multi-projecteurs, dépôt de fichiers), le mode mapping s'arrête, les panneaux restent en mode jeu, l'apprentissage MIDI est désactivé et les fenêtres Code, Cadrage 3D et Sous-titres ne sont ni affichées ni traitées. Restent permis : jouer les widgets, le noir, les cues, le choix de sortie, l'aperçu et le plein écran.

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

## Interface revue (run 27)

- Charte d'interface (`docs/dev/ui-audit/CHARTE.md`) et jetons d'espacement, de rayon et de trait dans `theme.rs` ; banc d'audit `scripts/ui-audit.sh` (deux tailles d'écran, détecteur de textes coupés, chevauchements et doubles bordures).
- Liaison : une icône de lien au bout de la ligne du réglage remplace le bouton « Lier à un canal » ; son menu choisit source et canal, puis règle Échelle, Décalage, Borner, Délier. Une couleur a un sous-menu R, G, B, A. Clic droit sur l'icône : Apprendre MIDI. L'état lié s'affiche en vert sous le nom (« R <- LFO lent.value ») ; la liste « Modulations » disparaît. Un câble lâché sur une couleur demande la composante.
- Clic droit sur la ligne d'un réglage : Ajouter au panneau. Épingle et Exposer sur le composant deviennent des icônes.
- Menus : raccourcis dans une colonne à droite ; menu Projection. Barre d'outils : état d'Ableton (en attente, connecté et BPM, port occupé, indisponible). Barre d'état : indicateur « N nœuds en erreur » qui mène au nœud.
- Fenêtres flottantes, dialogues, visionneuse, cadrage, notes, courbes, cues, export : marges, bordures simples, pluriels et libellés revus.

## Documentation

- Nouvelle page **Jouer en live** (FR et EN) : apprentissage MIDI, panneaux, vue de performance, déroulé d'un concert.
- La page **Presets et cues** renvoie vers cette page.
- Pages Interface, Nœuds et liens, Shader, Jouer en live et les autres pages qui citaient « Lier à un canal » décrivent l'icône de lien ; nouvelle capture du menu de liaison.
- Page **Projection** (FR et EN) réécrite en guide du vidéo-mapping : les quatre nœuds de calage, le mode mapping avec ses touches, l'assistant multi-projecteurs et les conseils de calage.
