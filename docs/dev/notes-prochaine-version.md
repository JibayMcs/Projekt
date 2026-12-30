# Notes de la prochaine version

À reporter dans `CHANGELOG.md` (partie Français) et `CHANGELOG.en.md` (partie English), sous une
section `## [X.Y.Z] - AAAA-MM-JJ`, au moment de la release : `scripts/release.sh` exige les deux.

## Français

Cette version corrige les cas où un projet, une scène ou un export pouvait être perdu.

### Nouveautés
- **Caler à la souris** : les nœuds Coin 4 points, Grille de déformation, Masque dessiné et Fondu de bord ont un bouton **Caler à la souris** dans leurs paramètres. Il lance le mode mapping sur la sortie reliée au nœud.

### Corrections
- **Fermer Projekt** avec des modifications non enregistrées pose maintenant la question : Enregistrer, Ne pas enregistrer ou Annuler. Elle nomme le projet et la scène concernés, et la fenêtre reste ouverte si l'enregistrement échoue.
- **Ce que vous êtes en train de taper** (code, note, nom de nœud) est pris en compte avant d'enregistrer, de fermer ou de changer de projet.
- **Après un arrêt brutal**, le travail non enregistré est rechargé et signalé comme tel, sans toucher à votre fichier. Le travail d'un autre projet ou d'une seconde fenêtre est mis de côté et proposé à la reprise.
- **Scènes** : leurs modifications sont copiées à part et proposées à la reprise après un arrêt brutal. Une scène ne peut plus écraser le projet principal, et une scène demandée par un projet n'arrive plus dans le suivant.
- **Plusieurs fenêtres de Projekt** ne s'écrasent plus leur copie automatique.
- **Explorateur de fichiers** : un chemin choisi après un changement de projet n'est plus utilisé.
- **Export** : une vidéo existante n'est remplacée qu'après confirmation dans la fenêtre, et seulement quand le nouvel export est complet. Une nouvelle séquence d'images va dans un nouveau dossier au lieu de se mélanger à l'ancienne. Un export annulé ou en échec ne supprime plus rien d'existant.
- **Enregistrement en direct** : deux enregistrements lancés dans la même seconde ne s'écrasent plus. « Enregistré » s'affiche une fois le fichier vraiment terminé, une erreur est signalée, et quitter Projekt ferme d'abord les fichiers.

## English

This version fixes the cases where a project, a scene or an export could be lost.

### New features
- **Align with the mouse**: the Corner Pin, Grid Warp, Drawn Mask and Edge Blend nodes have an **Align with the mouse** button in their settings. It starts mapping mode on the output the node is connected to.

### Fixes
- **Closing Projekt** with unsaved changes now asks: Save, Don't save or Cancel. The question names the project and the scene concerned, and the window stays open if the save fails.
- **What you are still typing** (code, note, node name) is taken into account before saving, closing or switching projects.
- **After an abrupt stop**, unsaved work is reloaded and reported as such, without touching your file. Work from another project or from a second window is set aside and offered back.
- **Scenes**: their changes are copied aside and offered back after an abrupt stop. A scene can no longer overwrite the main project, and a scene requested by one project no longer lands in the next one.
- **Several Projekt windows** no longer overwrite each other's automatic copy.
- **File explorer**: a path chosen after the project changed is no longer used.
- **Export**: an existing video is only replaced after you confirm it in the window, and only once the new export is complete. A new image sequence goes to a new folder instead of mixing with the old one. A canceled or failed export no longer deletes anything that existed.
- **Live recording**: two recordings started within the same second no longer overwrite each other. "Saved" shows once the file is really finished, an error is reported, and quitting Projekt closes the files first.
