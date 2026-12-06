# Interface de Projekt (refonte UI/UX)

Projekt se pilote « en direct » : tout ce qu'il faut pendant une séance est à portée de souris, sans
ouvrir de menu.

## Barre d'outils (sous le menu)

De gauche à droite, chaque contrôle a une infobulle :

- **Lecture / pause du temps** (Espace) et le temps du projet. En pause le bouton est ambre.
- **Aperçus** : mode d'aperçu (Tous en temps réel, Sortie seule, Au survol, Figés), mémorisé.
- **Sortie** : plein écran des sorties (F11) et ouverture des fenêtres de sortie (grisés sans nœud Sortie écran).
- **Transport** : choix de la source.
  - *Ableton* : indicateur Projekt Link (clic : fenêtre des slots et scènes).
  - *Lecteur audio* : début, lecture / pause, barre de position (clic ou glisser pour se déplacer),
    temps `m:ss / m:ss`. Le premier Lecteur audio du projet est piloté (celui qui est sélectionné
    en priorité). Sans choix explicite, la source est le lecteur audio si le projet en contient un.
- **Cadence et charge** (à droite) : i/s avec une pastille verte, ambre ou rouge, et une barre qui montre le
  coût d'évaluation par rapport au budget d'une image à 60 i/s.
- **Cadence de rendu** (barre d'outils, à côté des aperçus) : limite de la cadence du moteur et des
  sorties. `Illimitée` (aucune attente, présentation sans synchronisation : sert à mesurer le coût
  réel d'une image), `30`, `60`, `120 i/s` (une image au plus toutes les 1/N s) ou `Synchro écran`
  (une image par rafraîchissement, défaut). Le choix est mémorisé dans `frame_rate.txt` du dossier de
  configuration et s'applique au lancement suivant comme au changement. Le mode de présentation
  est celui de la surface principale (egui-wgpu) : une fenêtre de sortie séparée peut garder le sien.

## Panneau de gauche : Bibliothèque et Arborescence

Deux onglets (Ctrl+B, Ctrl+E). La **bibliothèque** liste tous les types de nœuds par catégorie, avec les
couleurs d'en-tête de l'éditeur (Texture, Canaux, Ableton, Audio, 3D, Composant, Sortie) :

- recherche dans les noms, catégories et descriptions ;
- infobulle : description, identifiant, ports d'entrée et de sortie ;
- **glisser** un nœud vers l'éditeur le crée sous le pointeur (cadre bleu pendant le glisser) ; un
  **double-clic** l'ajoute au centre de la vue ;
- catégories repliables (la recherche les déplie toutes).

## Projets récents

**Fichier > Ouvrir un projet récent** liste les 10 derniers projets ouverts ou enregistrés, le plus récent en
premier ; l'infobulle donne le dossier. Un clic ouvre le projet (avec confirmation si le projet courant est
modifié). Au survol d'une ligne, une croix rouge la retire de la liste sans toucher au fichier ;
**Effacer la liste** la vide. Un fichier introuvable est grisé (existence revérifiée au plus une fois par
seconde). L'écran d'accueil montre la même liste.

La liste est écrite dans `recent.txt` du dossier de configuration, un chemin par ligne. Un chemin qui n'est
pas en UTF-8 valide, ou qui contient un saut de ligne, n'est pas mémorisé.

## Glisser-déposer de fichiers

Déposer un fichier du gestionnaire de fichiers dans l'éditeur crée le bon nœud, nommé d'après le fichier,
au point du dépôt (plusieurs fichiers : en cascade, une seule sélection) :

| Extension | Nœud |
|---|---|
| mp4, mov, mkv, webm, avi, m4v | Vidéo |
| png, jpg, jpeg, webp | Image |
| mp3, wav, flac, ogg, m4a, aac | Lecteur audio |
| gltf, glb | Import glTF |
| projekt-comp | composant importé |
| projekt | projet ouvert (avec confirmation si le projet courant est modifié) |

Le chemin est relatif au projet quand le fichier est dans son dossier, absolu sinon. Pendant le survol,
une surcouche annonce ce qui sera créé. Un fichier non pris en charge donne une notification.

## Notifications (toasts)

Les messages bruts de la barre d'état sont remplacés par des notifications en bas à droite : liseré de
couleur par niveau (information, fait, attention, erreur), durée selon le niveau (4 s à 10 s), fondu final,
suspendues au survol, fermées d'un clic. Un message identique ne s'empile pas.

## Menus contextuels (clic droit)

Le clic droit sur le fond de l'éditeur n'ouvre plus de menu : il trace un rectangle de sélection (glissé). Les actions de
l'ancien menu du fond (ajout d'un nœud, note, cadre, coller, tout sélectionner, ranger, tout cadrer) sont
dans la recherche de nœuds, ouverte par Tab ou Maj+A sous la souris, et dans les menus Édition et Affichage (tout cadrer).

- **Nœud** : copier, couper, dupliquer, grouper, épingler l'aperçu, cadrer, délier les entrées, supprimer ;
  entrées de composant, de Sortie écran (fenêtre, plein écran) et de Lecteur audio (lecture, début) selon le type.
- **Fil** : délier, aller au nœud source ou destination. (egui-snarl délie un fil dès le clic droit : le menu
  l'intercepte.)

## État vide

Un projet sans nœud affiche un accueil : projets récents (voir plus haut), gestes de départ (Tab ou Maj+A, glisser le clic droit pour une sélection rectangulaire,
déposer un fichier, Ctrl+B, Espace, F1), boutons Bibliothèque, Ouvrir, Importer un composant, et les exemples du dépôt (`examples/v3`, dossier
`PROJEKT_EXAMPLES` pour un autre) à ouvrir d'un clic.

## Raccourcis

F1 ou `?` ouvre la fenêtre d'aide, groupée par thème (source : `aide::RACCOURCIS`). Nouveautés : Ctrl+B
(bibliothèque), Ctrl+E (arborescence), F1.

## Mise en page mémorisée

Les largeurs des panneaux gauche et droit (séparateurs déplaçables), l'onglet et l'état du panneau de gauche
sont écrits dans `layout.txt` du dossier de configuration (`clé=valeur`), une fois le séparateur relâché.
Les valeurs sont bornées (160 à 700 px) : un fichier abîmé ne casse pas l'interface.

## Nœuds 3D et Lecteur audio

Les nœuds Géométrie (catégorie « Geometrie » du registre) ont la couleur de la catégorie 3D, et leur aperçu
est la sortie `apercu` (ombré ou fil de fer). Le Lecteur audio garde la couleur Audio et montre sa
position : barre de progression et `Lecture m:ss / m:ss` dans le nœud. `value.lfo` (catégorie « Valeur »)
prend la couleur Canaux. Le projet de test `tests/fixtures/scene-3d-audio.projekt` réunit une scène 3D pilotée par
un Lecteur audio (`tests/fixtures/audio/ton.wav`).

## Captures avant / après

Prises sous Xvfb avec `scripts/gui-test.sh` (scénarios `scripts/gui-test/redesign-*.scenario`), dans
`docs/captures/refonte-ux/avant` (binaire d'avant la refonte) et `docs/captures/refonte-ux/apres` :

| Sujet | Avant | Après |
|---|---|---|
| Soleil | `avant/soleil.png` | `apres/soleil.png` |
| Menu du fond (Soleil) | `avant/soleil-menu-fond.png` | `apres/soleil-menu-fond.png` |
| Pendules Ableton | `avant/pendules-ableton.png` | `apres/pendules-ableton.png` |
| GLSL | `avant/glsl.png` | `apres/glsl.png` |
| Scène 3D et Lecteur audio | `avant/scene-3d-audio.png` | `apres/scene-3d-audio.png` |
| État vide | - | `apres/etat-vide.png` |
| Dépôt d'un fichier audio, d'une image | - | `apres/depot-audio.png`, `apres/depot-image.png` |
| Menus de nœud, de fil | - | `apres/menu-noeud.png`, `apres/menu-fil.png` |
| Aide | - | `apres/aide-raccourcis.png` |
| Bibliothèque : recherche et glisser | - | `apres/bibliotheque-recherche.png`, `apres/bibliotheque-glisser.png` |
