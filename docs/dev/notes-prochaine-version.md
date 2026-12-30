# Notes de la prochaine version

À reporter dans `CHANGELOG.md` (partie Français) et `CHANGELOG.en.md` (partie English), sous une
section `## [X.Y.Z] - AAAA-MM-JJ`, au moment de la release : `scripts/release.sh` exige les deux.

## Français

Cette version ajoute les expressions sur les réglages, les simulations et les particules 3D sur la carte graphique, de nouvelles sources d'images, et corrige les cas où un projet, une scène ou un export pouvait être perdu.

### Nouveautés
- **Expressions** : un réglage peut être calculé par une formule (icône de lien, **Calculer par une expression**, ou `=` dans un champ numérique) à partir du temps, du tempo d'Ableton, des canaux d'un autre nœud ou des cellules d'un tableau, avec complétion et erreurs signalées sous le champ. Claude peut aussi les poser par MCP.
- **Tableau** : un nœud lit un CSV ou un TSV, saisi ou dans un fichier, publie les colonnes numériques en canaux et fournit des textes aux expressions.
- **Compute** : un nœud exécute un shader compute WGSL avec une mémoire conservée d'une image à l'autre.
- **Fluide** et **Réaction-diffusion** : deux simulations sur la carte graphique, pour la fumée, l'encre et les motifs vivants.
- **Particules 3D** : jusqu'à un million de particules, avec **Force de particules** et **Collision de particules** (dont une force écrite en WGSL), rendues en points, sprites, traits ou maillages, avec ombres pour les maillages et tri des sprites transparents.
- **Calques Photoshop** : un nœud lit un fichier PSD et sort l'image fusionnée, un calque ou un groupe, rechargé à chaque enregistrement.
- **Caméra de profondeur** et **Points de profondeur** : profondeur **simulée** ou rejouée depuis un enregistrement, en texture et en nuage de points. Aucun capteur réel n'est pris en charge.
- **Capture d'écran sous Wayland** (source `portal`) par la fenêtre de partage du système. Elle n'a pas encore été essayée sur une vraie session Wayland.
- **Anticrénelage** (FXAA) et **Points en texture** : adoucir les bords, et lire les points d'une géométrie dans un shader.
- **Shaders protégés** : une boucle infinie s'arrête après un budget d'itérations et le nœud avertit, au lieu de figer la carte graphique.
- **Caler à la souris** : les nœuds Coin 4 points, Grille de déformation, Masque dessiné et Fondu de bord ont un bouton **Caler à la souris** dans leurs paramètres. Il lance le mode mapping sur la sortie reliée au nœud.

### Corrections
- **Fermer Projekt** avec des modifications non enregistrées pose maintenant la question : Enregistrer, Ne pas enregistrer ou Annuler. Elle nomme le projet et la scène concernés, et la fenêtre reste ouverte si l'enregistrement échoue.
- **Ce que vous êtes en train de taper** (code, note, nom de nœud) est pris en compte avant d'enregistrer, de fermer ou de changer de projet.
- **Notes et cadres** : fermer la fenêtre de modification par la croix ou Échap garde votre texte. Ctrl+Z revient en arrière, **Annuler** abandonne.
- **Après un arrêt brutal**, le travail non enregistré est rechargé et signalé comme tel, sans toucher à votre fichier. Le travail d'un autre projet ou d'une seconde fenêtre est mis de côté et proposé à la reprise.
- **Scènes** : leurs modifications sont copiées à part et proposées à la reprise après un arrêt brutal. Une scène ne peut plus écraser le projet principal, et une scène demandée par un projet n'arrive plus dans le suivant.
- **Plusieurs fenêtres de Projekt** ne s'écrasent plus leur copie automatique.
- **Explorateur de fichiers** : un chemin choisi après un changement de projet n'est plus utilisé.
- **Export** : une vidéo existante n'est remplacée qu'après confirmation dans la fenêtre, et seulement quand le nouvel export est complet. Une nouvelle séquence d'images va dans un nouveau dossier au lieu de se mélanger à l'ancienne. Un export annulé ou en échec ne supprime plus rien d'existant.
- **Enregistrement en direct** : deux enregistrements lancés dans la même seconde ne s'écrasent plus. « Enregistré » s'affiche une fois le fichier vraiment terminé, une erreur est signalée, et quitter Projekt ferme d'abord les fichiers.

## English

This version adds expressions on settings, simulations and 3D particles on the graphics card, new picture sources, and fixes the cases where a project, a scene or an export could be lost.

### New features
- **Expressions**: a setting can be computed by a formula (link icon, **Compute with an expression**, or `=` in a number field) from time, the Ableton tempo, channels of another node or cells of a table, with completion and errors shown under the field. Claude can also set them over MCP.
- **Table**: a node reads a CSV or TSV, typed or from a file, publishes the number columns as channels and supplies texts to expressions.
- **Compute**: a node runs a WGSL compute shader with a memory kept from one frame to the next.
- **Fluid** and **Reaction-Diffusion**: two simulations on the graphics card, for smoke, ink and living patterns.
- **3D Particles**: up to a million particles, with **Particle Force** and **Particle Collider** (including a force written in WGSL), rendered as points, sprites, trails or meshes, with shadows for meshes and sorting of transparent sprites.
- **Photoshop Layers**: a node reads a PSD file and outputs the merged picture, a layer or a group, reloaded on every save.
- **Depth camera** and **Depth points**: **simulated** depth or depth played back from a recording, as a texture and a point cloud. No real sensor is supported.
- **Screen capture on Wayland** (`portal` source) through the sharing window of the system. It has not been tried on a real Wayland session yet.
- **Antialias** (FXAA) and **Points to texture**: smooth edges, and read the points of a geometry in a shader.
- **Guarded shaders**: an endless loop stops after an iteration budget and the node warns you, instead of freezing the graphics card.
- **Align with the mouse**: the Corner Pin, Grid Warp, Drawn Mask and Edge Blend nodes have an **Align with the mouse** button in their settings. It starts mapping mode on the output the node is connected to.

### Fixes
- **Closing Projekt** with unsaved changes now asks: Save, Don't save or Cancel. The question names the project and the scene concerned, and the window stays open if the save fails.
- **What you are still typing** (code, note, node name) is taken into account before saving, closing or switching projects.
- **Notes and frames**: closing the edit window with its cross or Escape keeps your text. Ctrl+Z takes it back, **Cancel** drops it.
- **After an abrupt stop**, unsaved work is reloaded and reported as such, without touching your file. Work from another project or from a second window is set aside and offered back.
- **Scenes**: their changes are copied aside and offered back after an abrupt stop. A scene can no longer overwrite the main project, and a scene requested by one project no longer lands in the next one.
- **Several Projekt windows** no longer overwrite each other's automatic copy.
- **File explorer**: a path chosen after the project changed is no longer used.
- **Export**: an existing video is only replaced after you confirm it in the window, and only once the new export is complete. A new image sequence goes to a new folder instead of mixing with the old one. A canceled or failed export no longer deletes anything that existed.
- **Live recording**: two recordings started within the same second no longer overwrite each other. "Saved" shows once the file is really finished, an error is reported, and quitting Projekt closes the files first.
