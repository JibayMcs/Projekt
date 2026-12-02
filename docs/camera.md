# Entrée caméra et carte d'acquisition HDMI (`texture.camera`)

Le nœud **Caméra** (`texture.camera`, catégorie Texture) affiche en direct l'image d'une webcam
ou d'une carte d'acquisition HDMI. Linux passe par **V4L2** (toutes les cartes UVC : Elgato Cam
Link, boîtiers HDMI vers USB génériques, webcams), Windows par **Media Foundation**.

## Utilisation

| Paramètre | Rôle |
|---|---|
| `device` | Nom du périphérique (texte). Vide : le premier trouvé. Un nom inconnu est gardé et affiché « (indisponible) » : le nœud attend que le périphérique revienne. |
| `format` | Mode demandé, chaque partie facultative : `1920x1080@60 MJPEG`, `1280x720`, `@30`, `NV12`. Vide (ou `auto`) : le meilleur mode. |
| `active` | Capture en marche. Désactivée, le périphérique est libéré et la dernière image reste affichée. |
| `mirror` | Miroir horizontal (retour de scène, webcam face à l'artiste). |
| `fit` | Remplir, Tout montrer ou Étirer dans la résolution de sortie (paramètres `tex_*` habituels). |
| `color_matrix`, `color_range` | Matrice YUV (BT.601 ou BT.709) et plage (limitée ou complète). Automatique : ce qu'annonce le pilote, sinon BT.601 sous 720 lignes et BT.709 au-delà, plage limitée. |

Sortie `channels` (Canaux) :

- `fps` : images reçues par seconde, mesurées sur le fil de capture (fenêtres d'une seconde) ;
- `connected` : 1 pendant la capture, 0 si le périphérique est absent, débranché ou la capture arrêtée.

Dans le panneau des paramètres, `device` et `format` sont des listes, comme la source du son :
la liste des périphériques présents (avec « Première caméra disponible »), puis la liste des
modes proposés par le périphérique choisi. Le champ de saisie sous la liste des formats accepte
toute autre demande : le mode le plus proche est pris.

**Choix du mode.** Taille la plus proche de la demande (sans taille demandée : la plus grande
parmi les modes d'au moins 25 images par seconde), puis cadence la plus proche (sans cadence :
la plus haute), puis un format non compressé avant MJPEG à égalité. Un format imposé que le
périphérique ne propose pas est une erreur qui liste les formats proposés.

**Sans périphérique.** Le nœud porte une erreur claire (« Aucune caméra ni carte d'acquisition
détectée », « Caméra « X » (indisponible) », « Caméra déconnectée »), `connected` passe à 0,
la dernière image est gardée et le rendu continue. Le texte d'information du nœud liste alors
les périphériques présents. Quand le périphérique revient, la capture reprend toute seule
(recherche chaque seconde, nouvel essai toutes les deux secondes après un échec d'ouverture).

**MCP.** `describe_node` d'un nœud `texture.camera` ajoute `details` :
`details.devices` (pour chaque périphérique : `name` à écrire dans `device`, `id` système,
`modes` : les textes acceptés par `format`) et `details.info` (périphérique et mode en cours).

## Fonctionnement

- `projekt_video::camera::Camera::open` lance un **fil de capture dédié** et rend la main
  aussitôt. Le fil cherche le périphérique par son nom, choisit le mode, capture, et se
  reconnecte seul. Le fil de rendu ne fait que prendre la **dernière image** (`latest`, un
  `try_lock` : jamais d'attente, pas de file d'images ; une image en retard est remplacée par
  la suivante).
- Changer de périphérique ou de format ouvre une nouvelle capture ; son fil attend (deux
  secondes au plus) que l'ancien ait libéré le périphérique, sans bloquer le rendu.
- **YUYV** et **NV12** sont transmis tels quels (lignes compactées) et convertis en RGB par un
  shader, comme la vidéo : YUYV envoyé en RGBA8 à demi-largeur (un texel = Y0 U Y1 V), NV12
  envoyé en une texture R8 (plan Y puis plan UV dessous). Une première passe convertit à la
  taille de la caméra (échantillon de chrominance le plus proche), une seconde applique
  ajustement et miroir avec un filtrage bilinéaire.
- **MJPEG** est décodé en RGBA sur le fil de capture par la crate `image` (zune-jpeg, déjà
  présente), qui ajoute d'elle-même les tables de Huffman par défaut qu'omettent les flux MJPEG.
  ffmpeg n'est pas nécessaire : le nœud fonctionne aussi sans la feature `video`.
- La liste des périphériques (`device_list`) est tenue à jour par un fil de veille toutes les
  trois secondes tant que quelqu'un la lit (panneau, MCP) ; les formats d'un périphérique déjà
  vu ne sont pas redemandés.

## Choix technique : accès direct plutôt que nokhwa

La capture appelle directement V4L2 (Linux) et Media Foundation (Windows), sans la crate
`nokhwa` :

- **Compilation croisée mingw.** Le backend Media Foundation de nokhwa (`nokhwa-bindings-windows`)
  vise MSVC et tire ses propres versions de `windows`, et son backend V4L2 passe par `v4l2-sys-mit`,
  généré par bindgen (libclang au moment de la compilation). L'accès direct n'ajoute aucune
  crate nouvelle : `libc` et `windows` 0.62.2 sont déjà dans `Cargo.lock` (seules des
  fonctionnalités de `windows` sont activées), en versions exactes.
- **Aucune DLL importée en plus.** Les quatre fonctions Media Foundation nécessaires
  (`MFStartup`, `MFCreateAttributes`, `MFEnumDeviceSources`,
  `MFCreateSourceReaderFromMediaSource`) sont chargées à l'exécution (`LoadLibraryW`,
  `GetProcAddress`) depuis `mfplat.dll`, `mf.dll` et `mfreadwrite.dll`. `projekt.exe` n'importe
  donc que des DLL déjà admises par `scripts/build-windows.sh`, et un Windows sans Media
  Foundation (éditions N sans le Media Feature Pack) démarre quand même : la capture y rapporte
  une erreur. Les interfaces COM sont appelées par les tables virtuelles de la crate `windows`.
- **Peu de code et maîtrisé.** V4L2 n'a besoin que d'une douzaine d'ioctls (`QUERYCAP`,
  `ENUM_FMT`, `ENUM_FRAMESIZES`, `ENUM_FRAMEINTERVALS`, `S_FMT`, `G_PARM`/`S_PARM`, `REQBUFS`,
  `QUERYBUF`, `QBUF`/`DQBUF`, `STREAMON`/`STREAMOFF`) et de leurs structures, déclarées à la main
  (`crates/projekt-video/src/camera/v4l2.rs`) avec des assertions de taille vérifiées contre
  `linux/videodev2.h`. Le contrôle de la reconnexion, des erreurs et du fil de capture reste
  dans Projekt.

## Limites connues

- **Formats** : YUYV, NV12 et MJPEG seulement. Les périphériques qui n'offrent que H.264, RGB,
  UYVY, P010 ou des formats 10 bits ne sont pas lus (erreur « aucun format lisible »).
- **V4L2 multi-plans** (`V4L2_CAP_VIDEO_CAPTURE_MPLANE`, certaines cartes PCIe et pilotes
  embarqués) : non géré, seules les captures mono-plan (toutes les UVC) sont listées. Les
  structures déclarées supposent une cible 64 bits.
- **Plage de tailles** (pilotes « stepwise ») : seules les tailles usuelles (640x480 à 4096x2160)
  comprises dans la plage, et la plus grande, sont proposées.
- **Cadence** : demandée au pilote (`S_PARM`, type de média MF) ; certains périphériques
  l'ignorent. Le canal `fps` donne la cadence réellement reçue. Une carte HDMI suit la cadence
  de la source branchée.
- **Matrice et plage** : V4L2 et MF ne les annoncent pas toujours ; en automatique, la règle
  BT.601 / BT.709 selon la hauteur s'applique. Les forcer si les couleurs sont fausses
  (fréquent avec une source HDMI en plage complète).
- **Windows** : `ReadSample` est bloquant sur le fil de capture : un changement de mode attend
  la fin de l'image en cours (au plus deux secondes avant d'essayer quand même). La compilation
  croisée est vérifiée, mais la capture Media Foundation n'a pas été essayée sur une machine
  Windows réelle dans ce dépôt.
- **Copie CPU** : chaque image passe par la mémoire système (pas d'import DMA-BUF ni de texture
  D3D partagée) ; en 4K60 YUYV cela représente environ 1 Go/s de copies.
- **Image du MJPEG** : décodée sur le CPU (un cœur suffit en 1080p60 sur une machine récente).

## Tests

Les tests n'ouvrent jamais la caméra de l'utilisateur : ils masquent le matériel
(`camera::set_hardware_enabled(false)`) et utilisent des **périphériques virtuels**
(`camera::add_virtual_device`) qui produisent des images synthétiques dans le format demandé et
passent par le même chemin que le matériel (compactage, décodage MJPEG, fil de capture,
reconnexion).

- `projekt-video` (`camera::tests`) : lecture du texte de format et aller-retour avec la liste
  des modes, choix du mode, noms rendus uniques et recherche par nom, codes FourCC, compactage
  des lignes avec marge, décodage MJPEG, conversion de référence, périphérique virtuel perdu
  quand il est retiré.
- `projekt-engine` (`operators::texture_camera::tests`) : conversion YUYV, NV12 et MJPEG par le
  shader comparée à la conversion de référence sur le CPU (écart d'au plus 2 sur 255), miroir,
  erreur claire et canaux à 0 sans périphérique, texte de format invalide, capture arrêtée,
  débranchement puis reconnexion automatique avec mesure de `fps`.
- `projekt-app` (`camera_input::tests`) : libellé « (indisponible) » et liste des formats.
