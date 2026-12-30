---
title: L'interface
description: Les panneaux, les raccourcis, annuler et enregistrer.
sidebar:
  order: 4
---

Projekt se pilote en direct : presque tout est à portée de souris, sans ouvrir de menu.

## Les zones de l'écran

- **Le menu** en haut : Fichier, Édition, Vue, Aide, Composant, Projection, Sortie. Les raccourcis clavier sont alignés à droite de chaque entrée.
- **La barre d'outils**, juste dessous :
  - lecture et pause du temps (Espace) ;
  - le mode d'aperçu des nœuds (tous en temps réel, sortie seule, au survol, figés) ;
  - la sortie (plein écran, fenêtres) ;
  - la source du temps musical (Ableton ou lecteur audio), avec l'état de la liaison Ableton (en attente, connecté avec son tempo en BPM, port occupé, indisponible) ;
  - la cadence : le nombre d'images par seconde, avec une pastille verte, ambre ou rouge.
- **L'éditeur de nœuds**, au centre : le grand espace où vous posez et reliez vos nœuds.
- **Le panneau de gauche** : la **Bibliothèque** (tous les nœuds, par catégorie, avec une recherche) et l'**Arborescence** du projet.
- **Le panneau de droite** : les réglages du nœud sélectionné. L'épingle de l'en-tête garde ce nœud affiché même si vous cliquez ailleurs. Au bout de chaque ligne de réglage, des icônes : le lien vers un canal (voir [Les nœuds et les liens](../noeuds-liens/)) et, dans un composant, **Exposer sur le composant**. Pour un nœud de code, il ouvre la fenêtre de code du nœud.
- **La barre d'état**, en bas : images par seconde, temps de rendu, nombre de nœuds et de liens, carte graphique utilisée. Quand des nœuds sont en erreur, un indicateur « N nœuds en erreur » apparaît : un clic amène l'éditeur sur le nœud fautif.

## Rouvrir un projet récent

Le menu **Fichier > Ouvrir un projet récent** liste les 10 derniers projets que vous avez ouverts ou enregistrés, le plus récent en haut. Survolez une ligne pour voir son dossier, cliquez pour ouvrir le projet. L'écran d'accueil, affiché quand le projet ne contient aucun nœud, propose la même liste.

- **Retirer une ligne** : au survol, une croix rouge apparaît au bout de la ligne. Elle retire le projet de la liste sans supprimer le fichier.
- **Tout effacer** : **Effacer la liste**, en bas du sous-menu.
- **Fichier introuvable** (déplacé, supprimé, disque débranché) : la ligne est grisée.

Un fichier dont le chemin contient un saut de ligne, ou des caractères qui ne sont pas de l'UTF-8 valide, n'est pas ajouté à la liste.

## Ajouter un nœud, de trois façons

1. **Tab** ou **Maj+A** : recherche sous la souris. Tapez quelques lettres, flèches pour choisir, Entrée. La recherche trouve aussi les mots-clés d'un nœud : tapez « export », « enregistrer » ou « mp4 » pour trouver la sortie fichier vidéo, « projecteur » pour la sortie plein écran.
2. **Bibliothèque** (Ctrl+B) : glissez le nœud vers l'éditeur, ou double-cliquez pour le poser au centre.
3. **Déposer un fichier** : glissez un fichier du gestionnaire de fichiers vers l'éditeur, le bon nœud est créé. Déposé sur un nœud qui accepte ce type de fichier, il remplit le paramètre de fichier de ce nœud à la place. Une police se dépose sur un nœud Texte.

| Fichier déposé | Nœud créé |
|---|---|
| mp4, mov, mkv, webm, avi, m4v | Vidéo |
| png, jpg, jpeg, webp | Image |
| mp3, wav, flac, ogg, m4a, aac | Lecteur audio |
| gltf, glb | Import glTF |
| projekt | le projet s'ouvre |

## Raccourcis à connaître

Appuyez sur **F1** ou **?** pour voir la liste complète dans Projekt.

| Raccourci | Effet |
|---|---|
| Ctrl+N, Ctrl+O, Ctrl+S | Nouveau, ouvrir, enregistrer |
| Ctrl+Maj+S | Enregistrer sous |
| Ctrl+Z, Ctrl+Maj+Z | Annuler, rétablir |
| Tab, Maj+A | Chercher et ajouter un nœud sous la souris |
| Ctrl+B, Ctrl+E | Bibliothèque, arborescence |
| Ctrl+C, Ctrl+X, Ctrl+V | Copier, couper, coller (à la position de la souris) |
| Ctrl+D | Dupliquer la sélection |
| Suppr | Supprimer la sélection |
| Ctrl+G, Ctrl+Maj+G | Grouper en composant, dégrouper |
| Ctrl+R | Ranger les nœuds de gauche à droite |
| Maj+clic | Ajouter à la sélection |
| Maj+glisser | Sélection par rectangle |
| Clic droit glissé | Sélection rectangulaire : sélectionner les nœuds que le rectangle touche (Maj : ajouter, Ctrl : retirer) |
| Ctrl+A | Tout sélectionner |
| F, Accueil | Cadrer la sélection, tout cadrer |
| Molette, Ctrl+molette | Défiler, zoomer |
| Espace | Lecture ou pause du temps (la sortie reste affichée) |
| F11 | Plein écran des sorties |
| F1 ou ? | Aide et raccourcis |

## Le clic droit et la sélection rectangulaire

- **Sur un nœud** : copier, dupliquer, grouper, épingler l'aperçu, délier les entrées, supprimer.
- **Sur un fil** : le délier, ou aller au nœud de départ ou d'arrivée.
- **Glissé sur le fond** : une sélection rectangulaire. Tracez un rectangle avec le bouton droit maintenu : à son relâchement, les nœuds qu'il touche (même en partie) sont sélectionnés. **Maj** ajoute ces nœuds à la sélection, **Ctrl** les retire. Un glissé qui part d'un nœud ne trace pas de rectangle.

Pour ajouter un nœud, une note, un cadre, coller ou tout ranger, appuyez sur **Tab** ou **Maj+A** : la recherche de nœuds s'ouvre sous la souris. Ses dernières lignes donnent ces actions, comme le menu **Édition**.

## Annuler, rétablir

Chaque action (déplacer, relier, régler, supprimer, coller) s'annule avec **Ctrl+Z** et se rétablit avec **Ctrl+Maj+Z**. Un groupe de nœuds déplacé d'un coup s'annule d'un coup. Le menu **Édition** fait la même chose.

Exemple : vous supprimez par erreur trois nœuds. Ctrl+Z, ils reviennent avec leurs liens.

## Enregistrer

- **Ctrl+S** : enregistrer dans le fichier courant. Si le projet n'a pas encore de nom, Projekt demande où le ranger.
- **Ctrl+Maj+S** : enregistrer sous un autre nom.

### Fermer Projekt

Si vous fermez la fenêtre principale (ou tapez Ctrl+Q) avec des modifications non enregistrées, Projekt demande : **Enregistrer**, **Ne pas enregistrer**, ou **Annuler**. La même question précède **Nouveau** et **Ouvrir**.

- Elle nomme ce qui n'est pas enregistré : le projet, la scène, ou les deux. **Enregistrer** écrit chacun dans son fichier ; un projet qui n'a pas encore de fichier ouvre d'abord « Enregistrer sous ».
- Ce que vous êtes en train de taper (code, note, cadre, nom de nœud) compte comme une modification et est enregistré avec le reste.
- Si l'enregistrement échoue, Projekt reste ouvert et la question affiche l'erreur. Annuler l'explorateur de fichiers le laisse aussi ouvert.
- **Ne pas enregistrer** abandonne vraiment ces modifications : elles ne reviennent pas au prochain démarrage.

Les enregistrements vidéo en cours sont fermés avant de quitter (voir [Enregistrer et exporter une vidéo](../enregistrer-exporter-video/)).

### Après un arrêt brutal : la session récupérée

Projekt garde une copie automatique de votre travail, sans toucher à vos fichiers. S'il s'arrête avant que vous ayez enregistré (plantage, coupure de courant), le démarrage suivant recharge ce travail et affiche un message « session récupérée » avec le nom du fichier : **Ctrl+S** pour le garder, ou **Fichier > Ouvrir** et **Ne pas enregistrer** pour revenir au fichier.

Une fenêtre **Session récupérée** s'affiche quand ce travail appartient à un autre projet que celui qui s'ouvre, par exemple après un double-clic sur un autre fichier `.projekt`, ou quand il vient d'une seconde fenêtre de Projekt ouverte en même temps : **Reprendre** ouvre ce travail, **Abandonner** le supprime, **Plus tard** repose la question au prochain démarrage. Si le document affiché est modifié, enregistrez-le avant de reprendre.

### Scènes

Pendant qu'une scène est chargée (voir [Jouer en live](../jouer-en-live/)), **Ctrl+S** enregistre la scène dans son fichier, et le projet principal dans le sien s'il a été modifié. Une scène ne s'enregistre jamais par-dessus le fichier du projet principal. Une demande de changement de scène est refusée tant qu'il reste des modifications non enregistrées.

Les modifications d'une scène sont aussi copiées à part. Après un arrêt brutal, une fenêtre **Scène récupérée** propose de **Reprendre** ces modifications, de les **Abandonner**, ou de décider **Plus tard**. Elle revient à l'ouverture du projet ou de la scène concernés. Le fichier de la scène ne change que quand vous enregistrez.

Les fichiers vidéo, image et audio du projet sont retrouvés par un chemin **relatif au projet** quand ils sont dans le même dossier. Gardez donc vos médias à côté du fichier `.projekt` : vous pourrez déplacer le dossier entier sur un autre ordinateur.

## Parcourir les fichiers

Chaque chemin de fichier ou de dossier a un bouton **Parcourir…** : il ouvre l'explorateur de fichiers de votre système, et le chemin choisi remplit le champ. C'est le cas des polices, du dossier d'enregistrement, du fichier de sous-titres, du fichier audio d'un lecteur, des scènes Ableton et de l'exécutable de Projekt dans le plugin Projekt Link. **Fichier > Ouvrir** et **Enregistrer sous** utilisent le même explorateur.

- L'explorateur tourne à part : l'interface reste utilisable pendant qu'il est ouvert. Un seul explorateur est ouvert à la fois.
- Si le fichier est dans le dossier du projet, le chemin est gardé **relatif** : le projet reste transportable.
- Le champ reste modifiable : vous pouvez aussi taper ou coller un chemin.

Sous **Windows** et **macOS**, l'explorateur est toujours disponible. Sous **Linux**, il faut le service **xdg-desktop-portal** (son interface FileChooser) ou le programme **zenity**. Sans l'un des deux, Projekt affiche « Explorateur de fichiers indisponible » et vous saisissez le chemin à la main.

## Notes, cadres et composants

- **Note et cadre** (en bas de la recherche Tab ou Maj+A, ou menu Édition) : un texte et un cadre coloré pour s'y retrouver. Déplacer un cadre emmène les nœuds qu'il recouvre.
- **Composant** : une boîte qui en contient d'autres. Sélectionnez des nœuds et tapez **Ctrl+G**. Double-cliquez sur le titre pour entrer dedans, Échap ou Retour arrière pour en sortir. Cela garde un grand projet lisible.

## Les notifications

Les messages (« fait », « attention », « erreur ») apparaissent en bas à droite et disparaissent seuls. Cliquez dessus pour les fermer.

## Ensuite

[Les nœuds et les liens](../noeuds-liens/).
