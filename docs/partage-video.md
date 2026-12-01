# Partage d'images : NDI, Spout, v4l2loopback

Projekt échange des images en direct avec d'autres logiciels (Resolume, OBS, TouchDesigner, une visio) par trois voies :

| Nœud | Rôle | Systèmes |
|---|---|---|
| `output.ndi` (Sortie NDI) | envoie une texture comme source NDI nommée sur le réseau | Linux, Windows |
| `texture.ndi` (Entrée NDI) | reçoit une source NDI du réseau | Linux, Windows |
| `output.spout` (Sortie Spout) | publie une texture comme émetteur Spout | Windows |
| `texture.spout` (Entrée Spout) | reçoit un émetteur Spout de la machine | Windows |
| `output.v4l2loopback` (Sortie webcam virtuelle) | écrit une texture dans `/dev/videoN` | Linux |

Le rendu n'attend jamais : les sorties relisent leur texture de façon asynchrone (une image de latence, en double tampon) et confient les pixels à un fil dédié ; les entrées reçoivent sur un fil dédié et le rendu ne fait que téléverser la dernière image. Les sorties relaient leur entrée : leur vignette montre ce qui est envoyé. Elles envoient à chaque image, qu'elles soient affichées ou non.

Paramètres communs des sorties : `active`, `width` et `height` (0 : la taille de l'entrée), `fps` (cadence d'envoi, 1 à 240). Paramètres communs des entrées : `source` (vide : la première trouvée), `active`, `fit` (Remplir, Tout montrer, Étirer), et les canaux `fps` (images reçues par seconde) et `connected` (1 tant que la source envoie).

## NDI

### Installer le runtime NDI

Projekt n'embarque pas NDI (SDK propriétaire, licence NDI) : il charge le runtime à l'exécution s'il est installé, sans lien à la compilation. Sans runtime, Projekt fonctionne normalement et les nœuds NDI affichent : « Runtime NDI introuvable : installez NDI Tools ou le NDI Runtime, puis relancez Projekt ».

- **Windows** : installer [NDI Tools](https://ndi.video/tools/) (ou seulement le NDI Runtime). L'installateur définit `NDI_RUNTIME_DIR_V6` (ou `_V5`), où Projekt trouve `Processing.NDI.Lib.x64.dll`.
- **Linux** : installer le SDK NDI pour Linux (ndi.video) ou le paquet de votre distribution (par exemple `libndi` sur Arch via l'AUR, `ndi-sdk` ailleurs), de sorte que `libndi.so` (ou `libndi.so.6` / `.5`) soit dans le chemin des bibliothèques (`/usr/lib`, `/usr/local/lib`, ou `LD_LIBRARY_PATH`).
- Partout, la variable `PROJEKT_NDI_LIBRARY` peut désigner directement le fichier de la bibliothèque.

Le runtime est cherché une seule fois : après l'avoir installé, relancez Projekt. NDI 5 ou plus récent est requis.

### Envoyer et recevoir

- `output.ndi` publie la source sous le nom choisi (`name`, « Projekt » par défaut). Les autres machines la voient sous la forme `MACHINE (Projekt)`. L'image part en RGBA 8 bits avec sa transparence ; l'info du nœud indique la taille, la cadence et le nombre de récepteurs connectés.
- `texture.ndi` liste dans le panneau les sources découvertes sur le réseau (découverte sur un fil dédié, rafraîchie en continu). Une source absente reste choisie et apparaît « (indisponible) » ; la réception reprend d'elle-même quand elle revient. Un nom peut aussi être saisi à la main.
- Les machines doivent être sur le même réseau local, avec la découverte mDNS autorisée par le pare-feu (ports 5353 UDP et 5960 et suivants TCP).

### Compatibilité

- **Resolume Arena / Avenue** : la sortie Projekt apparaît dans Sources > NDI ; une sortie NDI de Resolume (Output > Advanced > NDI) se reçoit dans `texture.ndi`.
- **OBS Studio** : avec le plugin DistroAV (anciennement obs-ndi), ajouter une source « NDI Source » et choisir `MACHINE (Projekt)` ; la sortie NDI d'OBS se reçoit dans `texture.ndi`.
- **TouchDesigner** : `NDI In TOP` pour recevoir Projekt, `NDI Out TOP` pour envoyer vers `texture.ndi`.
- La transparence est transmise (RGBA) ; les logiciels qui l'ignorent montrent l'image sur fond noir.

## Spout (Windows)

Spout partage des textures DirectX 11 entre applications d'une même machine. Projekt rend avec wgpu en DirectX 12 ou Vulkan, et wgpu n'offre pas de moyen sûr de partager ses textures avec DirectX 11. Projekt passe donc par la **mémoire du processeur** :

- `output.spout` relit la texture de façon asynchrone (BGRA 8 bits), puis un fil dédié la copie dans une vraie texture DX11 partagée, créée sur un petit périphérique D3D11 propre à Projekt. Pour les autres logiciels, c'est un émetteur Spout GPU ordinaire (Spout 2, format BGRA8, liste `SpoutSenderNames`).
- `texture.spout` copie la texture partagée de l'émetteur dans une texture de transit DX11 et la lit sur le processeur, puis la téléverse dans wgpu.

Limites de ce choix :

- un aller-retour par le processeur à chaque image : quelques millisecondes en 1080p, plus en 4K ; préférer une taille d'envoi raisonnable (`width`, `height`) ;
- une image de latence en sortie ;
- en entrée, seuls les formats RGBA8 et BGRA8 sont lus (les émetteurs en 16 ou 32 bits flottants sont refusés avec un message) ;
- si le nom est déjà pris par un autre émetteur, Projekt ajoute un suffixe (`Projekt_2`), affiché dans l'info du nœud.

Compatibilité : Resolume (Sources > Spout, et sortie Spout), TouchDesigner (`Syphon Spout In/Out TOP`), OBS (plugin Spout2 for OBS), et tout logiciel Spout 2.

Sous Linux, les nœuds Spout existent (un projet reste ouvrable partout) mais affichent « Spout n'existe que sous Windows ». Utilisez NDI à la place.

## v4l2loopback (Linux)

`output.v4l2loopback` transforme une texture en webcam virtuelle, lisible par OBS, un navigateur ou une visio (Zoom, Jitsi, Meet...).

Installer et charger le module :

```sh
sudo apt install v4l2loopback-dkms        # ou : sudo pacman -S v4l2loopback-dkms
sudo modprobe v4l2loopback devices=1 video_nr=10 card_label=Projekt exclusive_caps=1
```

- `video_nr=10` crée `/dev/video10` ; `card_label` est le nom vu par les applications.
- `exclusive_caps=1` est nécessaire pour Chrome, Firefox et la plupart des visios : le périphérique n'apparaît comme webcam qu'une fois que Projekt écrit dedans.
- Pour le charger à chaque démarrage : `/etc/modules-load.d/v4l2loopback.conf` (`v4l2loopback`) et `/etc/modprobe.d/v4l2loopback.conf` (`options v4l2loopback devices=1 video_nr=10 card_label=Projekt exclusive_caps=1`).
- Le compte doit appartenir au groupe `video`.

Le nœud choisit le premier périphérique v4l2loopback trouvé, ou celui du paramètre `device` (chemin `/dev/video10` ou nom de carte, liste dans le panneau). L'image est convertie en YUYV sur le GPU (BT.601 sous 720 lignes, BT.709 au-delà, plage limitée), le format que lisent toutes les applications ; la largeur est arrondie au pair. Taille par défaut 1280x720 à 30 i/s, ce qu'attendent les visios. Sans périphérique, le nœud indique la commande `modprobe` à lancer. Sous Windows, le nœud affiche « v4l2loopback n'existe que sous Linux » : utilisez NDI ou Spout.

Les visios retournent souvent l'aperçu de sa propre caméra ; ce que reçoivent les autres participants est dans le bon sens.

## Messages d'erreur

| Message | Cause |
|---|---|
| Runtime NDI introuvable | NDI Tools / NDI Runtime absent, ou `libndi.so` hors du chemin des bibliothèques |
| Source NDI « ... » (indisponible) | la source n'est pas visible sur le réseau (machine éteinte, autre sous-réseau, pare-feu) |
| Spout n'existe que sous Windows | nœud Spout ouvert sous Linux |
| Aucun périphérique v4l2loopback | module non chargé (`modprobe`, voir plus haut) |
| ... est occupé | une autre application écrit déjà dans le périphérique |

## Pour les développeurs

Le code est dans `crates/projekt-engine/src/share/` : `ndi.rs` (chargement dynamique par `libloading` des seules fonctions `NDIlib_*` utilisées, découverte, envoi, réception), `spout.rs` (protocole Spout 2 et D3D11 par la crate `windows`), `v4l2.rs` (ioctl écrits à la main), `readback.rs` (relecture GPU asynchrone en anneau de trois tampons), `pixels.rs` (formats et conversions de référence), `input.rs` et `output.rs` (parties communes des nœuds). Les tests vérifient les formats et conversions, l'absence de runtime (erreur claire, pas de plantage) et, si le runtime NDI est installé sur la machine de test, un envoi puis une réception NDI en local (sinon le test l'indique et s'arrête).
