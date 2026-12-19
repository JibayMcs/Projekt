---
title: Jouer en live
description: Piloter un set depuis un contrôleur MIDI avec l'apprentissage, construire des panneaux de contrôle, jouer dans la vue de performance (F10), et dérouler un concert.
sidebar:
  order: 25
  hidden: true
---

Un concert ne se fait pas dans l'éditeur. Vous construisez les réglages à l'avance (presets, cues, panneaux), vous branchez vos contrôleurs, puis vous jouez dans la **vue de performance**, qui met les panneaux de contrôle au premier plan, avec une barre en haut et l'aperçu de la sortie à côté, sans le graphe.

Cette page suit l'ordre d'un spectacle : d'abord le pilotage MIDI, ensuite les panneaux, puis la vue de performance, et pour finir un déroulé type.

Les presets et les cues sont expliqués dans [Presets et cues](../presets-et-cues/). La sortie vers le projecteur est dans [Sortie et performance](../sortie-performance/).

## Apprendre un contrôle MIDI

Plutôt que de régler un fichier de configuration, vous indiquez à Projekt le contrôle à utiliser : il retient le prochain message reçu.

1. Branchez votre contrôleur et lancez Projekt.
2. Dans le panneau de droite, faites un clic droit sur l'icône de lien au bout de la ligne du réglage à piloter (un fader, un potard, un pad...), puis **Apprendre MIDI**. L'entrée se trouve aussi en bas du menu qu'ouvre un clic gauche sur cette icône.
3. Projekt attend : le réglage clignote. Touchez le fader, le potard ou la touche de votre contrôleur.
4. C'est appris. Le réglage suit désormais ce contrôle.

Pour annuler l'attente, appuyez sur **Échap**. **Oublier MIDI** (même menu) retire le lien. Un réglage appris affiche sous son nom une ligne verte qui porte la mention « MIDI ».

Ce qui se passe dans le graphe : Projekt crée un nœud **Entrée MIDI** (`channels.midi_in`) nommé « MIDI : (nom de votre appareil) », à côté du réglage. Un second contrôle du même appareil réutilise ce nœud. Un autre appareil reçoit le sien. Une seule annulation (Ctrl+Z) défait l'apprentissage.

Le réglage garde sa plage : un fader qui va de 0 à 1 reste de 0 à 1 sur votre contrôle. Seuls les réglages numériques simples (nombre, entier) et les composantes d'une couleur s'apprennent :

- une **couleur** s'apprend composante par composante : le menu de son icône de lien a un sous-menu **R**, **G**, **B** et **A**, chacun avec sa propre entrée **Apprendre MIDI** ;
- un **vecteur entier** (position XY, vecteur 3D, ou couleur liée d'un bloc dans un ancien projet) ne peut pas suivre un seul contrôle : l'entrée **Apprendre MIDI** est désactivée, avec l'explication au survol. Liez-le à un canal par le menu de son icône de lien ;
- un **booléen** (case à cocher) n'a pas d'entrée **Apprendre MIDI** : il ne se lie pas à un canal. Pour le piloter en concert, posez un bouton ou un interrupteur dans un panneau de contrôle.

Dans un panneau de contrôle, un widget relié à un réglage qui ne s'apprend pas (pad XY, booléen, composante de vecteur) montre lui aussi l'entrée **Apprendre MIDI** désactivée, avec l'explication au survol.

## Panneaux de contrôle

Un panneau est une grille de widgets : des faders, des potards, des pads de presets, des GO. Vous le construisez une fois, puis vous le jouez.

Ouvrez-le par le menu **Vue**, **Panneaux**. La fenêtre peut s'ancrer dans l'éditeur ou se détacher sur un autre écran.

### Construire un panneau

1. Cliquez **+** pour créer un panneau. Choisissez son nombre de colonnes.
2. Passez en **mode édition** (le bouton de la fenêtre).
3. Cliquez **Ajouter un widget** et choisissez le type :
   - **Fader** (vertical ou **Fader horizontal**), **Potard**, **Bouton (momentané)**, **Interrupteur**, **Pad XY** : ils pilotent un réglage d'un nœud, choisi par nœud puis réglage dans la liste ;
   - **Pad de preset** : rappelle un preset que vous avez capturé dans [Presets et cues](../presets-et-cues/). S'il n'y en a pas, la liste le dit ;
   - **GO (cue suivant)** et **Cue précédent** : avancent ou reculent dans la liste de cues ;
   - **Texte** : un libellé, sans action.
4. Glissez un widget pour le déplacer, tirez son coin pour le redimensionner, et faites un clic droit pour le supprimer.
5. Dans les propriétés d'un widget, vous réglez le libellé, la couleur et la plage du réglage piloté.

Un réglage qui est déjà piloté par un canal affiche sa valeur en lecture seule : le widget suit le canal.

### Jouer un panneau

Quittez le mode édition avec le bouton de la fenêtre. Le panneau passe alors en mode jeu : les faders et les potards répondent à votre souris ou à votre contrôleur, et les pads déclenchent leur preset.

### Le MIDI des pads

Un pad de preset et les boutons GO et Cue précédent n'ont pas de réglage : leur déclencheur est propre au widget.

1. En mode jeu, faites un clic droit sur le pad, puis **Apprendre MIDI**.
2. Appuyez sur la touche de votre contrôleur. Le menu du widget affiche le message retenu (« Note 36 », ou « CC 21 (ch. 3) » si le canal n'est pas le 1).
3. Chaque message de ce contrôle déclenche le pad. Un message répété en rafale n'en déclenche qu'un toutes les 250 ms environ, ce qui évite qu'un potard qui tourne fasse défiler la liste.
4. **Oublier MIDI** retire le déclencheur.

Le déclencheur est lié à l'appareil qui l'a envoyé : deux contrôleurs peuvent avoir la même note sans se gêner.

## La vue de performance

La vue de performance remplace l'éditeur dans la fenêtre principale. Elle sert à jouer, pas à construire : les panneaux de contrôle passent en premier, une barre en haut, et l'aperçu de la sortie à gauche.

### Les panneaux d'abord

Les panneaux occupent toute la zone sous la barre, à droite de l'aperçu. Le panneau tient en entier dans cette zone, sans défilement : la taille des cases suit la largeur et la hauteur disponibles, et une ligne qui ne contient que du texte (widget Texte) prend la hauteur d'une ligne de texte, pas celle d'une case. Ils restent en mode jeu : faders, potards, pads et boutons répondent tout de suite, et vous ne pouvez ni les déplacer ni les redessiner pendant le set. Quand le projet a plusieurs panneaux, un bouton par panneau permet de choisir celui qui est affiché.

### Quand le projet n'a pas de panneau

La vue ne reste pas vide. Elle dit en une phrase ce qu'est un panneau, et propose **Créer un panneau de jeu**. Ce panneau, nommé « Jeu », contient :

- un pad par preset, grand, quatre par ligne, dans l'ordre du projet ;
- sur la ligne sous les pads, **Retour** et **GO**, quand le projet a au moins une cue.

Un projet sans preset ni cue reçoit un texte qui explique comment ajouter des widgets depuis l'éditeur (F10). Le panneau de jeu se crée en une seule étape d'annulation, après une confirmation (voir Le verrou).

### La barre du haut

Une seule barre, de gauche à droite :

- le **cadenas**, qui rappelle le verrou (voir plus bas) ;
- la **cue courante** et la **suivante** (« aucune » avant le premier GO ou en fin de liste), avec une barre de progression qui n'apparaît que pendant un fondu ;
- les boutons **Retour** (cue précédente) et **GO** (cue suivante) ;
- le bloc **Master** : **Noir (fondu)**, **Coupe**, et la **durée du fondu** (de 0 à 20 secondes, 2 par défaut) ;
- la liste **Sortie**, seulement quand le projet a plusieurs sorties écran ;
- à droite : le bouton de sortie (croix), le plein écran de la fenêtre, le bouton qui replie l'aperçu, puis les indicateurs : la lumière **MIDI** (elle s'allume à chaque message reçu), l'état de la liaison **Ableton** (Projekt Link), le coût GPU d'une image, et la cadence de la sortie en i/s.

### L'aperçu

La colonne de gauche montre la sortie choisie : la liste **Sortie** de la barre, ou la seule sortie du projet. L'aperçu garde le format de la sortie et prend 30 % de la largeur par défaut. La poignée entre l'aperçu et les panneaux le rend plus large ou plus étroit, entre 15 % et 60 % de la largeur. Le bouton de la barre le replie complètement, et les panneaux prennent toute la largeur. Le noir voile l'aperçu comme il voile les sorties. Sans nœud **Sortie écran**, l'aperçu affiche « Aucun nœud Sortie écran à montrer ».

### La liste des cues

Sous l'aperçu, la colonne de gauche liste toutes les cues du projet, dans l'ordre : leur numéro, leur nom et la durée de leur fondu (« coupe » quand il n'y en a pas). La cue courante est surlignée, la suivante (celle que joue GO) est encadrée et marquée d'une flèche. La liste sert à se repérer : un clic sur une cue ne la joue pas, ce sont GO, Retour et les touches qui jouent les cues. Sans cue, la colonne le dit en une phrase et rappelle que les cues se créent dans l'éditeur (panneau **Presets et cues**).

### Entrer et sortir

- **F10** bascule entre l'éditeur et la vue de performance. Ça marche même en tapant dans un champ.
- Le bouton du moniteur, dans la barre d'outils de l'éditeur, fait la même chose.
- Dans la vue, **F10** ou la croix de la barre revient à l'éditeur.

Quand la vue est affichée, les menus, la barre d'outils, la barre d'état et les panneaux latéraux de l'éditeur sont masqués.

### Les raccourcis

| Touche | Effet |
|---|---|
| **Espace** | GO : cue suivante |
| **Retour arrière** | cue précédente |
| **1** à **9** | rappelle le preset 1 à 9, dans l'ordre du projet |
| **B** | fondu vers le noir, ou retour à l'image |
| **F10** | retour à l'éditeur |

Les raccourcis marchent aussi quand une fenêtre de sortie (sur le projecteur, par exemple) a le focus : la touche n'agit qu'une fois, comme dans la fenêtre principale. Ils ne jouent pas pendant que vous tapez dans un champ de texte. Une touche combinée avec Ctrl, Maj ou Alt n'est pas un raccourci de la vue.

Un pad rappelle son preset avec le fondu de sa cue si le preset est dans la liste de cues, sinon avec un fondu d'une seconde. Le pad allumé est celui du preset en train de fondre, quel que soit ce qui a lancé le fondu (clic, touche 1 à 9, MIDI, GO ou Retour) ; il s'éteint à la fin du fondu.

### Le noir

Le bloc **Master** a deux boutons : **Noir (fondu)**, qui fond en la durée réglée, et **Coupe**, qui passe au noir ou revient à l'image tout de suite. La touche **B** fait le même fondu que le bouton **Noir (fondu)**. Le noir voile aussi les sorties, pas seulement l'aperçu.

### Le verrou

Quand la vue de performance est affichée, la **structure** du graphe est **verrouillée**, mais les valeurs jouées restent modifiables (widgets des panneaux, pads, GO, noir) ainsi que le choix d'écran des sorties. Sont refusés, avec un message :

- les actions qui changent la structure du graphe : nouveau projet, ouvrir, annuler et rétablir, grouper, dégrouper, arranger, importer, couper, coller, dupliquer, encapsuler, ajouter un commentaire, ajouter un nœud, changer la résolution, ouvrir l'assistant multi-projecteurs ;
- le **dépôt de fichiers** dans la fenêtre (aucun nœud n'est créé, aucun projet ne s'ouvre) ;
- le **mode mapping** : il s'arrête si un mapping était en cours ;
- le **mode Édition** des panneaux : les panneaux restent en mode jeu ;
- l'**apprentissage MIDI** : « Apprendre MIDI » et « Oublier MIDI » n'apparaissent pas dans le menu des widgets, et un contrôle entendu pendant la vue n'est pas appris.

Les fenêtres **Code**, **Cadrage 3D** et **Sous-titres** ne sont ni affichées ni traitées pendant la vue. Elles reviennent à la sortie de la vue, sans perte d'état (annuler et rétablir des sous-titres compris).

Restent permis : jouer les widgets (faders, boutons, XY, pads de presets, GO et Retour des cues), ce qui modifie des valeurs de paramètres (elles entrent dans l'historique), le noir, les cues, le choix d'écran des sorties, l'aperçu et le plein écran, ainsi que le bouton **Créer un panneau de jeu** quand le projet n'a pas de panneau. C'est la seule exception documentée au verrou : elle ajoute un panneau, jamais de nœud ni de lien. Comme Annuler est refusé dans la vue, la création demande d'abord une confirmation ; pour retirer le panneau ensuite, revenez à l'éditeur (F10). Le cadenas dans la barre le rappelle. Pour modifier le graphe, le mapping ou l'apprentissage MIDI, revenez à l'éditeur avec F10.

## Déroulé type d'un concert

**Avant, dans l'éditeur.**

1. Construisez la scène : les nœuds, les sorties (voir [Sortie et performance](../sortie-performance/)).
2. Capturez vos presets dans **Presets et cues**, puis faites la liste des cues avec **+ Cue**.
3. Construisez vos panneaux avec les widgets dont vous avez besoin, et les pads de presets. Si le projet n'a pas de panneau, la vue propose le panneau de jeu.
4. Branchez le contrôleur, et apprenez les contrôles : les pads, GO, les faders utiles.
5. Enregistrez le projet.

**Le jour J, sur place.**

1. Branchez le projecteur, puis réglez la **Sortie écran** sur son écran et passez-la en plein écran (**F11**).
2. Ouvrez la vue de performance (**F10**). Vérifiez dans la barre que la cadence (i/s) reste régulière, et surveillez le coût GPU.
3. Si le projet a plusieurs sorties, choisissez dans la liste **Sortie** celle à montrer dans l'aperçu.
4. Testez quelques pads et GO, puis revenez au noir (**B**) pour vérifier le fondu.

**Pendant le set.**

- Avancez avec **Espace** ou avec le GO de votre contrôleur. Reculez avec **Retour arrière** si besoin.
- Déclenchez un état précis avec les pads (touches **1** à **9**, ou votre contrôleur).
- Utilisez **B** pour les coupures et les silences, et **Coupe** pour une coupure franche.
- Ne modifiez ni le graphe ni l'apprentissage MIDI pendant le set : ils sont verrouillés. Les réglages se jouent directement dans les panneaux, en mode jeu.

**Après le set.** Revenez à l'éditeur avec **F10** et enregistrez le projet.

## Ensuite

- [Presets et cues](../presets-et-cues/) pour les fondus et la liste de cues.
- [Sortie et performance](../sortie-performance/) pour la sortie vers le projecteur et la fluidité.
