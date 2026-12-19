---
title: "Mains et gestes, piloter Ableton"
description: "Jouer avec les mains grâce à un Leap Motion ou à une caméra, utiliser les canaux et les gestes, puis piloter Ableton Live en MIDI ou avec le plugin Projekt Link Control."
sidebar:
  order: 22
---

Projekt suit vos mains et en fait des **canaux** : position, orientation, doigts, pincement, poing, balayages. Ces canaux animent n'importe quel réglage dans Projekt, et peuvent repartir vers **Ableton Live** pour tourner un filtre, lancer une scène ou jouer une note.

| Nœud | Identifiant | Rôle |
|---|---|---|
| **Leap Motion** | `channels.leap_motion` | les mains vues par un capteur Ultraleap |
| **Suivi des mains** | `channels.hand_tracking` | les mains trouvées dans une image (webcam, vidéo, NDI) par un modèle d'IA local |
| **Sortie MIDI** | `channels.midi_out` | envoie des canaux en MIDI vers un port |
| **Contrôle Ableton** | `ableton.control` | envoie des canaux au plugin Projekt Link Control, sans port MIDI |

Les deux sources de mains ont les **mêmes sorties, les mêmes canaux et les mêmes réglages communs** : un projet construit avec l'une fonctionne avec l'autre.

## Essayer sans matériel

Ajoutez un nœud **Leap Motion** ou **Suivi des mains** et cochez **Mains de démonstration (sans capteur)** (`demo`). Deux mains synthétiques bougent en boucle sur 8 secondes : la gauche dérive, pince et balaie vers la droite, la droite ferme le poing, écarte les doigts puis disparaît un court instant. Idéal pour préparer un projet chez soi.

Chaque source a deux sorties :

- `output` : les canaux, à lier aux réglages ou à envoyer en MIDI ;
- `skeleton` : une texture avec le dessin des mains (main gauche bleue, main droite orange, fond transparent par défaut), à envoyer dans un **Flou**, un **Composite** ou une **Rétroaction**.

Pour flouter le squelette en un halo net, donnez un alpha de 1 au **Fond du squelette** (noir opaque), puis placez le squelette par-dessus son flou avec un **Composite** en mode Addition.

## Leap Motion

Le nœud **Leap Motion** a besoin du service **Ultraleap Hand Tracking**, installé à part. Projekt le charge au démarrage du nœud ; sans lui, le nœud l'indique et le reste de Projekt fonctionne normalement.

### Installer sous Linux

Le dépôt APT officiel d'Ultraleap (`repo.ultraleap.com`) n'existe plus depuis 2025. On installe à la main les paquets `.deb` de **Gemini 5.17**, conservés par l'Internet Archive. Cette procédure vise une machine Debian ou Ubuntu en 64 bits (x86_64). Ultraleap ne la maintient plus.

1. Si vous aviez ajouté l'ancien dépôt, retirez-le, sinon `apt update` signale une erreur :

   ```sh
   sudo rm -f /etc/apt/sources.list.d/ultraleap.list
   ```

2. Téléchargez le service (environ 700 Mo) et le panneau de contrôle dans un dossier vide :

   ```sh
   mkdir ~/ultraleap && cd ~/ultraleap
   base=https://web.archive.org/web/20260124060130if_/https://repo.ultraleap.com/apt/pool/main/u
   wget "$base/ultraleap-hand-tracking-service/ultraleap-hand-tracking-service_5.17.1.0-a9f25232-1.0_amd64.deb"
   wget "$base/ultraleap-hand-tracking-control-panel/ultraleap-hand-tracking-control-panel_1125862.deb"
   ```

3. Vérifiez les empreintes avant d'installer. Ce sont celles des fichiers d'origine, telles que l'archive les a conservées :

   ```sh
   md5sum *.deb
   ```

   | Paquet | MD5 attendu |
   |---|---|
   | `ultraleap-hand-tracking-service` | `9161434c093d6a4a3cbaf759929bec3c` |
   | `ultraleap-hand-tracking-control-panel` | `9c524513e915038cf7374ce99b7622ee` |

4. Installez avec `apt`, qui ajoute les dépendances :

   ```sh
   sudo apt install ./ultraleap-hand-tracking-service_*.deb ./ultraleap-hand-tracking-control-panel_*.deb
   ```

5. Acceptez la licence si l'installation ne vous l'a pas demandé :

   ```sh
   leapctl eula
   ```

### Règle udev pour le capteur (f182:0003)

Le Leap Motion Controller d'origine apparaît sur l'USB avec l'identifiant `f182:0003` (vérifiez avec `lsusb`). La règle livrée par le paquet peut ne pas donner les droits d'accès : ajoutez la vôtre.

```sh
echo 'SUBSYSTEM=="usb", ATTR{idVendor}=="f182", ATTR{idProduct}=="0003", MODE="0660", GROUP="plugdev", TAG+="uaccess"' \
  | sudo tee /etc/udev/rules.d/99-leapmotion.rules
sudo udevadm control --reload-rules
sudo udevadm trigger --subsystem-match=usb --action=add
sudo systemctl restart ultraleap-hand-tracking-service
```

Débranchez puis rebranchez le capteur.

Le pilote webcam du noyau (`uvcvideo`) peut aussi réclamer le capteur en même temps que le service : `dmesg` affiche alors « interface 0 claimed by uvcvideo while 'leapd' sets config », et le service finit par ne plus l'ouvrir (« Failed to open LMC »). Cette règle l'en détache sans toucher à vos webcams :

```sh
echo 'ACTION=="bind", SUBSYSTEM=="usb", DRIVER=="uvcvideo", ATTRS{idVendor}=="f182", ATTRS{idProduct}=="0003", RUN+="/bin/sh -c '"'"'echo -n %k > /sys/bus/usb/drivers/uvcvideo/unbind'"'"'"' \
  | sudo tee -a /etc/udev/rules.d/99-leapmotion.rules
sudo udevadm control --reload-rules
```

### Vérifier avec le panneau de contrôle Ultraleap

Lancez le panneau de contrôle (dans le menu des applications, ou avec `ultraleap-hand-tracking-control-panel`). Il doit voir le capteur et afficher vos mains. Tant que ce n'est pas le cas, Projekt ne les verra pas non plus. Si le service ne répond pas :

```sh
systemctl status ultraleap-hand-tracking-service
```

### Installer sous Windows

1. Ouvrez la page de téléchargement du [Leap Motion Controller](https://www.ultraleap.com/downloads/leap-controller/) et téléchargez l'installateur **Ultraleap Hand Tracking** pour Windows. Projekt est écrit pour l'interface LeapC de Gemini 5.x ; la page propose aussi Hyperion, plus récent.
2. Lancez l'installateur, puis branchez le capteur.
3. Ouvrez le panneau de contrôle Ultraleap : il doit afficher vos mains.
4. Démarrez Projekt et ajoutez le nœud **Leap Motion**.

Projekt cherche `LeapC.dll` dans `Program Files\Ultraleap` puis dans le `PATH`. Sous Linux, il cherche `libLeapC.so` dans les dossiers du service. Pour une installation ailleurs, indiquez le fichier de la bibliothèque dans la variable d'environnement `PROJEKT_LEAPC_LIBRARY`.

### Ce que dit le nœud

| Message | Que faire |
|---|---|
| « Service Ultraleap introuvable (... absent) » | installer le service, ou définir `PROJEKT_LEAPC_LIBRARY` |
| « Service Ultraleap Hand Tracking injoignable » | démarrer le service |
| « Service Ultraleap trouvé, aucun capteur branché » | brancher le capteur, vérifier la règle udev |
| « Capteur branché, en attente d'images » | le service est en pause ou démarre |
| « Capteur actif : ... images/s » | tout va bien |

Projekt réessaie tout seul toutes les 2 secondes.

### Placer le capteur

| Réglage | Effet |
|---|---|
| **Orientation du capteur** (`orientation`) | Bureau, face vers le haut (par défaut) ; Suspendu, face vers le bas ; Face à l'utilisateur |
| **Zone du capteur : coin minimal** et **coin maximal** (`leap_volume_min`, `leap_volume_max`) | la boîte, en millimètres, qui correspond à la plage 0 à 1 des canaux. Par défaut 40 cm de large, de 8 à 45 cm du capteur, 30 cm de profondeur |

## Suivi des mains par caméra

Le nœud **Suivi des mains** trouve jusqu'à deux mains dans n'importe quelle image, avec le modèle MediaPipe Hands exécuté sur le processeur de votre machine : rien à installer, aucune connexion, aucune image envoyée ailleurs.

1. Ajoutez un nœud **Caméra** (voir [Caméra et carte HDMI](../camera-et-carte-hdmi/)).
2. Reliez sa sortie `output` à l'entrée `input` de **Suivi des mains**.
3. Pour une webcam face à vous, gardez **Vue miroir (selfie, pour une webcam face à soi)** cochée (par défaut) et laissez le miroir du nœud Caméra désactivé : votre main droite est à droite et reconnue comme telle.

| Réglage | Effet | Par défaut |
|---|---|---|
| **Vue miroir** (`mirror`) | retourne l'image avant l'analyse | activé |
| **Mains suivies au maximum** (`max_hands`) | 1 ou 2 | 2 |
| **Seuil de détection d'une main** (`detection_threshold`) | plus haut : moins de fausses mains | 0,5 |
| **Seuil de présence pour garder une main** (`presence_threshold`) | plus bas : la main est perdue moins vite | 0,5 |

Le nœud affiche la cadence d'analyse, le temps d'inférence et le nombre de mains. L'image occupe toute la largeur de l'espace des mains : avec une image 16/9, la hauteur ne va que de 0,22 à 0,78. Pour retrouver une course complète, réglez **Volume d'interaction : coin minimal** sur `(0, 0.22, 0)` et **coin maximal** sur `(1, 0.78, 1)`. La profondeur est estimée depuis une seule image : elle est moins fiable qu'avec un Leap Motion.

## Les canaux

Chaque nom de canal commence par un préfixe :

- `l_` : la main gauche ;
- `r_` : la main droite ;
- `a_` : la première main visible, gardée tant qu'elle reste là. Parfait pour jouer d'une seule main.

Les canaux existent toujours, même sans main visible. Sauf mention contraire, ils vont de 0 à 1. Dans le tableau, ajoutez le préfixe : `a_pinch`, `r_palm_y`.

### Position et mouvement

| Canal | Sens |
|---|---|
| `presence` | 1 si la main est visible, sinon 0 |
| `confidence` | confiance du suivi |
| `palm_x` | position de la paume : 0 à gauche, 1 à droite |
| `palm_y` | hauteur de la paume : 0 en bas, 1 en haut |
| `palm_z` | profondeur : 0 près de l'écran, 1 vers votre corps |
| `roll` | inclinaison dans le plan de l'écran : augmente quand les doigts penchent à droite. 0,5 : doigts vers le haut |
| `pitch` | augmente quand le bout des doigts revient vers vous. 0,5 : main droite, paume face à l'écran |
| `yaw` | augmente quand la paume se tourne vers la droite. 0,5 : paume face à l'écran |
| `vel_x`, `vel_y`, `vel_z` | vitesse de la paume, signée, en volumes par seconde |
| `speed` | vitesse totale de la paume |
| `thumb_x` ... `pinky_z` | position du bout de chaque doigt : `thumb` (pouce), `index`, `middle` (majeur), `ring` (annulaire), `pinky` (auriculaire), sur `x`, `y`, `z` |

### Forme de la main

| Canal | Sens |
|---|---|
| `pinch` | pincement : 1 quand le pouce et l'index se touchent |
| `fist` | poing : 1 quand les quatre doigts sont repliés |
| `openness` | main ouverte à plat : 1 ; fermée : près de 0 |
| `curl_thumb` ... `curl_pinky` | flexion de chaque doigt : 0 tendu, 1 replié |
| `spread` | écartement des doigts : 0 serrés, 1 bien écartés |

### Gestes

Une **impulsion** vaut 1 un court instant (un seul calcul) puis revient à 0. Une **porte** vaut 1 tant que le geste est tenu.

| Canal | Type | Geste |
|---|---|---|
| `tap` | impulsion | coup sec de l'index vers l'écran ou vers le bas |
| `swipe_left`, `swipe_right` | impulsion | balayage horizontal rapide de la paume |
| `swipe_up`, `swipe_down` | impulsion | balayage vertical rapide de la paume |
| `pinch_press` | impulsion | le pouce et l'index se pincent |
| `pinch_release` | impulsion | ils se séparent |
| `pinch_gate` | porte | pincement tenu |
| `fist_press` | impulsion | le poing se ferme |
| `fist_release` | impulsion | il se rouvre |
| `fist_gate` | porte | poing tenu |
| `enter` | impulsion | la main apparaît |
| `leave` | impulsion | la main disparaît (les portes ouvertes se relâchent) |

### Deux mains

Ces canaux n'ont pas de préfixe.

| Canal | Sens |
|---|---|
| `hands_count` | nombre de mains visibles (0, 1 ou 2) |
| `hands_distance` | distance entre les deux paumes |
| `hands_angle` | angle de la ligne entre la paume gauche et la droite : 0,5 à l'horizontale, augmente dans le sens inverse des aiguilles d'une montre |
| `hands_x`, `hands_y`, `hands_z` | point au milieu des deux paumes |

## Réglages communs

| Réglage | Effet | Par défaut |
|---|---|---|
| **Mains de démonstration (sans capteur)** (`demo`) | mains synthétiques | désactivé |
| **Lissage des canaux** (`hand_smoothing`) | adoucit les valeurs continues ; les gestes restent immédiats | 0,05 s |
| **Volume d'interaction : coin minimal** et **coin maximal** (`hand_volume_min`, `hand_volume_max`) | la partie de l'espace étirée sur 0 à 1 : réduisez-la pour bouger moins | `(0, 0, 0)` et `(1, 1, 1)` |
| **Miroir horizontal** (`hand_mirror_x`) | inverse la gauche et la droite des positions | désactivé |
| **Délai avant de perdre une main** (`hand_hold`) | évite les coupures quand le suivi hésite | 0,15 s |
| **Main perdue** (`hand_on_loss`) | Garder les dernières valeurs, ou Revenir au repos | garder |
| **Pincement : seuil d'appui** et **de relâche** (`hand_pinch_on`, `hand_pinch_off`) | quand la porte du pincement s'ouvre et se ferme | 0,8 et 0,6 |
| **Poing : seuil d'appui** et **de relâche** (`hand_fist_on`, `hand_fist_off`) | idem pour le poing | 0,75 et 0,55 |
| **Balayage : vitesse de la paume** (`hand_swipe_speed`) | vitesse à atteindre pour un balayage | 1,5 volume par seconde |
| **Tape : vitesse de l'index** (`hand_tap_speed`) | vitesse à atteindre pour une tape | 0,5 volume par seconde |
| **Délai entre deux gestes** (`hand_cooldown`) | évite les doubles déclenchements | 0,3 s |
| **Couleur de la main gauche** et **droite**, **Fond du squelette**, **Épaisseur des os**, **Rayon des articulations** | le dessin de la sortie `skeleton` | bleu, orange, transparent, 3 px, 5 px |

## Piloter Ableton

Deux chemins mènent à Ableton. Les deux nœuds partagent les mêmes **16 associations**.

| | **Sortie MIDI** (port MIDI) | **Contrôle Ableton** (plugin) |
|---|---|---|
| Port MIDI virtuel | oui (Linux) ou loopMIDI (Windows) | aucun, passe par Projekt Link |
| **MIDI Map** d'Ableton (volumes, envois, appareils d'Ableton, scènes) | oui | non |
| Notes, CC, pitch bend vers une piste (instruments, plugins) | oui | oui |

### Les associations

Reliez la sortie `output` de la source de mains à l'entrée `input` du nœud, puis remplissez une association par réglage à piloter. Le numéro `{n}` va de 1 à 16.

| Réglage | Effet |
|---|---|
| **{n} - Active** | allume ou éteint l'association |
| **{n} - Canal source** | le nom du canal, par exemple `a_pinch` |
| **{n} - Message** | CC 7 bits, CC 14 bits (MSB/LSB), Note déclenchée, Note tenue (gate), Pitch bend, Aftertouch canal, Program change |
| **{n} - Numéro de CC ou de note** | de 0 à 127 (CC 14 bits : de 0 à 31). Par défaut 20 à 35 |
| **{n} - Canal MIDI** | de 1 à 16 |
| **{n} - Entrée minimale** et **maximale** | la plage du canal étirée sur toute la plage MIDI ; minimum plus grand que le maximum : sens inversé |
| **{n} - Courbe** | Linéaire, Exponentielle, Logarithmique |
| **{n} - Vélocité fixe** et **Canal de vélocité** | pour les notes ; un canal (de 0 à 1) remplace la vélocité fixe |

Une **Note déclenchée** part à chaque fois que la valeur dépasse la moitié de la plage : c'est le bon choix pour une impulsion. Une **Note tenue (gate)** dure tant que la valeur reste au-dessus : c'est le bon choix pour une porte.

Réglages du nœud : **Cadence maximale par association** (60 Hz), **Zone morte** (ignore les variations minimes), **Durée des notes déclenchées** (100 ms). L'état du nœud signale un canal source mal orthographié. Les notes tenues sont relâchées quand le nœud est délié ou supprimé. Rien n'est envoyé pendant un export vidéo.

### Chemin 1 : la Sortie MIDI

#### Sous Linux : un port virtuel

1. Ajoutez un nœud **Sortie MIDI**. Gardez **Type de port** sur « Port virtuel (Linux ; sous Windows, port existant) ».
2. Gardez le nom `Projekt` ou choisissez le vôtre dans **Nom du port**. Le nœud crée un port ALSA que les autres logiciels voient comme une entrée MIDI.

#### Ableton sous Wine

Ableton lancé avec Wine voit ce port ALSA comme n'importe quelle entrée MIDI. Wine dresse la liste des ports au démarrage : **lancez Projekt avec la Sortie MIDI avant Ableton**. Si le port manque, quittez Ableton et relancez-le. Si vous renommez le port, relancez aussi Ableton.

#### Sous Windows : loopMIDI

Windows ne permet pas à Projekt de créer un port. Installez [loopMIDI](https://www.tobias-erichsen.de/software/loopmidi.html) (ou utilisez Windows MIDI Services), créez un port nommé `Projekt`, puis saisissez ce nom (ou une partie) dans **Nom du port** et choisissez **Port existant**. Laissez loopMIDI ouvert pendant le live.

#### Régler Ableton

Dans **Préférences**, **Link, Tempo & MIDI**, repérez l'entrée dont le nom contient `Projekt` :

- activez **Remote** (Télécommande) pour le MIDI Map ;
- activez **Track** (Piste) pour recevoir des notes sur une piste.

#### Associer avec le MIDI Map et le solo

Les mains bougent tout le temps et plusieurs canaux changent à la fois : le MIDI Map d'Ableton attraperait n'importe lequel. Le réglage **Solo pour le MIDI Map** résout cela.

1. Dans Ableton, ouvrez le MIDI Map (**Ctrl+M**, **Cmd+M** sur Mac).
2. Cliquez sur le réglage d'Ableton à piloter.
3. Dans Projekt, mettez **Solo pour le MIDI Map** sur le numéro de l'association (par exemple 1). Seule cette association envoie, et fait aussitôt un petit va-et-vient qu'Ableton capte.
4. Pour la suivante, cliquez sur un autre réglage dans Ableton, puis mettez le solo sur 2, etc.
5. Quittez le MIDI Map et **remettez le solo à 0** (tout envoie).

Un Program change ne fait pas de va-et-vient, pour ne pas charger de preset par surprise. Dans la fenêtre du MIDI Map, vous pouvez réduire la plage d'Ableton (Min et Max) du réglage associé.

#### Enregistrer l'automation

1. En vue **Arrangement**, activez le bouton d'armement de l'automation (**Automation Arm**).
2. Lancez l'enregistrement de l'arrangement et jouez avec les mains : les mouvements des réglages associés s'écrivent en courbes d'automation.
3. Arrêtez. Avant de relire, désactivez les associations concernées (ou décochez **Remote**) : sinon les mains reprennent la main sur l'automation. Cliquez sur **Réactiver l'automation** dans Ableton si un réglage reste en dehors de sa courbe.

Pour enregistrer des **notes** plutôt que de l'automation, réglez l'entrée **MIDI From** d'une piste MIDI sur le port `Projekt`, armez la piste et enregistrez un clip.

### Chemin 2 : le plugin Projekt Link Control

**Projekt Link Control** est un quatrième plugin du bundle [Projekt Link](../../musique/ableton-link/) (VST3 Windows, utilisable aussi dans Ableton sous Wine). Il reçoit les valeurs du nœud **Contrôle Ableton** et les joue en MIDI sur sa piste, sans port virtuel ni loopMIDI.

1. Dans Ableton, créez une piste MIDI (par exemple « Projekt Control ») et posez-y **Projekt Link Control** (instruments). Choisissez son **Slot** (1 à 16).
2. Sur la piste à piloter, réglez **MIDI From** sur la piste « Projekt Control », puis, dans le second menu, sur **Projekt Link Control** (la sortie du plugin, pas seulement « Pre FX » ou « Post FX »).
3. Mettez **Monitor** sur **In** sur cette piste (ou armez-la).
4. Dans Projekt, ajoutez **Contrôle Ableton**, choisissez le même **Slot** et remplissez les associations.
5. Le nœud affiche « Plugin Projekt Link Control du slot N connecté » dès que le plugin répond.

Les notes jouent l'instrument de la piste ; les CC, le pitch bend et l'aftertouch vont aux instruments et aux plugins qui les écoutent (utilisez leur **MIDI Learn**, avec le **Solo** du nœud pour n'envoyer qu'une association). Le **MIDI Map d'Ableton n'écoute pas le MIDI routé entre pistes** : pour les réglages des appareils d'Ableton, les envois ou les scènes, utilisez la Sortie MIDI, ou un appareil Max for Live qui associe les CC reçus à des réglages.

Si Projekt se tait pendant 5 secondes, ou si le nœud est supprimé, le plugin relâche toutes les notes.

## Recettes

Chaque recette part d'un nœud **Leap Motion** ou **Suivi des mains** relié à une **Sortie MIDI**. Un seul nœud Sortie MIDI porte les quatre.

| Association | Canal source | Message | Numéro | Canal MIDI |
|---|---|---|---|---|
| 1 | `a_pinch` | CC 7 bits | 20 | 1 |
| 2 | `a_swipe_right` | Note déclenchée | 60 | 2 |
| 3 | `a_fist_gate` | Note tenue (gate) | 36 | 1 |
| 4 | `a_palm_y` | CC 7 bits | 23 | 1 |

### Le pincement ouvre un filtre et floute l'image

1. Dans Ableton, associez la fréquence d'un **Auto Filter** à l'association 1 (MIDI Map, puis solo 1).
2. Dans Projekt, reliez `skeleton` (ou toute autre image) à un **Flou**. Cliquez sur l'icône de lien au bout de la ligne **Rayon** (**Lier à un canal**), choisissez la source de mains et le canal `a_pinch`, avec une échelle de 40 et un décalage de 0.

Vous pincez : le filtre bouge et l'image se brouille, du même geste. La **Courbe** Exponentielle ou Logarithmique de l'association ajuste la réponse du filtre.

### Un balayage lance une scène

Associez le bouton de lancement d'une scène d'Ableton à l'association 2 (MIDI Map, puis solo 2). Un balayage vers la droite lance la scène. Si elle part trop facilement, montez **Balayage : vitesse de la paume**. Dupliquez avec `a_swipe_left` et la note 61 pour une autre scène.

### Le poing joue une note

Réglez le **MIDI From** d'une piste instrument sur le port `Projekt`, canal 1 (pour ne pas recevoir la note du balayage), et **Monitor** sur **In** : tant que le poing est fermé, la note 36 sonne. Pour qu'une main plus haute joue plus fort, mettez `a_palm_y` dans **3 - Canal de vélocité**. Cette recette marche aussi telle quelle avec **Contrôle Ableton**.

### La hauteur de la main dose la réverbération

Associez le potentiomètre d'envoi vers la piste de retour **Reverb** à l'association 4 (MIDI Map, puis solo 4). Main basse : son sec ; main haute : noyé. Réglez **4 - Entrée minimale** à 0,2 et **maximale** à 0,8 pour couvrir toute la course sans forcer, et gardez **Main perdue** sur « Garder les dernières valeurs » pour que le son ne saute pas quand la main sort.

## Ensuite

[Les nœuds et les liens](../noeuds-liens/) détaille les modulations, et [Contrôleurs MIDI et OSC](../../musique/controleurs-midi-et-osc/) le sens inverse : recevoir des contrôleurs dans Projekt.
