---
title: Jouer en live
description: Piloter un set depuis un contrôleur MIDI avec l'apprentissage, construire des panneaux de contrôle, jouer dans la vue de performance (F10), et dérouler un concert.
sidebar:
  order: 25
  hidden: true
---

Un concert ne se fait pas dans l'éditeur. Vous construisez les réglages à l'avance (presets, cues, panneaux), vous branchez vos contrôleurs, puis vous jouez dans la **vue de performance**, qui montre la sortie et les commandes sans le graphe.

Cette page suit l'ordre d'un spectacle : d'abord le pilotage MIDI, ensuite les panneaux, puis la vue de performance, et pour finir un déroulé type.

Les presets et les cues sont expliqués dans [Presets et cues](../presets-et-cues/). La sortie vers le projecteur est dans [Sortie et performance](../sortie-performance/).

## Apprendre un contrôle MIDI

Plutôt que de régler un fichier de configuration, vous indiquez à Projekt le contrôle à utiliser : il retient le prochain message reçu.

1. Branchez votre contrôleur et lancez Projekt.
2. Faites un clic droit sur le réglage à piloter (un fader, un potard, un pad...), puis **Apprendre MIDI**.
3. Projekt attend : le réglage clignote. Touchez le fader, le potard ou la touche de votre contrôleur.
4. C'est appris. Le réglage suit désormais ce contrôle.

Pour annuler l'attente, appuyez sur **Échap**. **Oublier MIDI** (même menu) retire le lien.

Ce qui se passe dans le graphe : Projekt crée un nœud **Entrée MIDI** (`channels.midi_in`) nommé « MIDI : (nom de votre appareil) », à côté du réglage. Un second contrôle du même appareil réutilise ce nœud. Un autre appareil reçoit le sien. Une seule annulation (Ctrl+Z) défait l'apprentissage.

Le réglage garde sa plage : un fader qui va de 0 à 1 reste de 0 à 1 sur votre contrôle. Seuls les réglages numériques simples (nombre, entier) et les composantes d'une couleur s'apprennent :

- une **couleur** s'apprend composante par composante : chacune de ses lignes R, G, B et A a sa propre entrée **Apprendre MIDI** ;
- un **vecteur entier** (position XY, vecteur 3D, ou couleur liée d'un bloc dans un ancien projet) ne peut pas suivre un seul contrôle : l'entrée **Apprendre MIDI** est désactivée, avec l'explication au survol. Liez-le à un canal par le menu **Lier à un canal** ;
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
2. Appuyez sur la touche de votre contrôleur. Le menu du widget affiche le message retenu (« Note 36 », ou « CC 21 / 3 » si le canal n'est pas le 1).
3. Chaque message de ce contrôle déclenche le pad. Un message répété en rafale n'en déclenche qu'un toutes les 250 ms environ, ce qui évite qu'un potard qui tourne fasse défiler la liste.
4. **Oublier MIDI** retire le déclencheur.

Le déclencheur est lié à l'appareil qui l'a envoyé : deux contrôleurs peuvent avoir la même note sans se gêner.

## La vue de performance

La vue de performance remplace l'éditeur dans la fenêtre principale. Elle montre :

- un **aperçu** de la sortie choisie (la liste **Sortie**, en haut à gauche) ;
- la **grille des presets**, un pad par preset, numérotés de 1 à 9 pour les neuf premiers ;
- la colonne des **cues** : le cue courant, le suivant, la barre d'avancement du fondu, et les boutons **GO** et **Retour** ;
- le bloc **Master** : le noir, avec sa durée de fondu ;
- le **panneau de contrôle** sélectionné, en mode jeu.

En haut, à droite : le bouton de sortie, le plein écran de la fenêtre, et les indicateurs (la lumière **MIDI** s'allume à chaque message reçu, puis la cadence de la sortie et le coût GPU).

### Entrer et sortir

- **F10** bascule entre l'éditeur et la vue de performance. Ça marche même en tapant dans un champ.
- Le bouton du moniteur, dans la barre d'outils, fait la même chose.

### Les raccourcis

| Touche | Effet |
|---|---|
| **Espace** | GO : cue suivant |
| **Retour arrière** | cue précédent |
| **1** à **9** | déclenche le pad de preset correspondant (dans l'ordre de la grille) |
| **B** | fondu vers le noir, ou retour à l'image |
| **F10** | retour à l'éditeur |

Les raccourcis marchent aussi quand c'est une fenêtre de sortie (sur le projecteur, par exemple) qui a le focus : la touche agit une seule fois, comme dans la fenêtre principale. Les raccourcis ne jouent pas pendant que vous tapez dans un champ de texte. Une touche combinée avec Ctrl ou Maj n'est pas un raccourci de la vue.

Un pad rappelle son preset avec le fondu de son cue s'il en a un, sinon avec un fondu d'une seconde. Le pad allumé est celui qui est en train de fondre.

### Le noir

Le bloc **Master** a deux boutons : **Noir (fondu)**, qui fond en la durée réglée (de 0 à 20 secondes, 2 par défaut), et **Coupe**, qui passe au noir ou revient à l'image tout de suite. La touche **B** fait le fondu. Le noir voile aussi les sorties, pas seulement l'aperçu.

### Le verrou

Quand la vue de performance est affichée, la **structure** du graphe et les outils d'édition sont **verrouillés**, mais les valeurs jouées restent modifiables (widgets des panneaux, pads, GO, noir) ainsi que le choix d'écran des sorties. Sont refusés, avec un message :

- les actions qui changent la structure du graphe (ajouter, supprimer, couper, coller, dupliquer, grouper, réorganiser, changer la résolution, ouvrir l'assistant multi-projecteurs) ;
- le **mode Édition** des panneaux : déplacer, redimensionner ou supprimer un widget. Les panneaux restent en mode jeu ;
- l'**apprentissage MIDI** : « Apprendre MIDI » et « Oublier MIDI » n'apparaissent pas dans le menu des widgets, et un contrôle entendu pendant la vue n'est pas appris ;
- le **mode mapping** et l'**assistant multi-projecteurs** ;
- le **dépôt de fichiers** (aucun nœud n'est créé, aucun projet ne s'ouvre) ;
- les fenêtres **Code**, **Cadrage 3D** et **Sous-titres** : elles ne sont ni affichées ni traitées, et réapparaissent à la sortie de la vue, sans perte d'état (annuler et rétablir des sous-titres compris).

Restent permis : jouer les widgets (faders, boutons, XY, pads de presets, GO des cues), ce qui modifie des valeurs de paramètres (elles entrent dans l'historique), le noir, le choix d'écran des sorties et les cues. Le cadenas dans l'en-tête le rappelle. Pour modifier le graphe, le mapping ou l'apprentissage MIDI, revenez à l'éditeur avec F10.

## Déroulé type d'un concert

**Avant, dans l'éditeur.**

1. Construisez la scène : les nœuds, les sorties (voir [Sortie et performance](../sortie-performance/)).
2. Capturez vos presets dans **Presets et cues**, puis faites la liste des cues avec **+ Cue**.
3. Construisez un panneau avec les widgets dont vous avez besoin, et les pads de presets.
4. Branchez le contrôleur, et apprenez les contrôles : les pads, GO, les faders utiles.
5. Enregistrez le projet.

**Le jour J, sur place.**

1. Branchez le projecteur, puis réglez la **Sortie écran** sur son écran et passez-la en plein écran (**F11**).
2. Vérifiez que la cadence reste régulière dans la barre d'outils, et le coût GPU dans la vue de performance.
3. Ouvrez la vue de performance (**F10**), et choisissez la sortie à montrer dans l'aperçu.
4. Testez quelques pads et GO, puis revenez au noir (**B**) pour vérifier le fondu.

**Pendant le set.**

- Avancez avec **Espace** ou avec le GO de votre contrôleur. Reculez avec **Retour arrière** si besoin.
- Déclenchez un état précis avec les pads (touches **1** à **9**, ou votre contrôleur).
- Utilisez **B** pour les coupures et les silences, et **Coupe** pour une coupure franche.
- Ne modifiez ni le graphe ni l'apprentissage MIDI pendant le set : ils sont verrouillés. Les réglages se jouent directement dans le panneau, en mode jeu.

**Après le set.** Revenez à l'éditeur avec **F10** et enregistrez le projet.

## Ensuite

- [Presets et cues](../presets-et-cues/) pour les fondus et la liste de cues.
- [Sortie et performance](../sortie-performance/) pour la sortie vers le projecteur et la fluidité.
