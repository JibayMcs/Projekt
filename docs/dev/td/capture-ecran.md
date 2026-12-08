# Capture d'écran ou de fenêtre

Équivalent du Screen Grab TOP de TouchDesigner : `texture.screen_capture` (Capture d'écran) donne en direct l'image d'un écran ou d'une fenêtre (navigateur, autre logiciel) comme texture.

## Paramètres

| Paramètre | Effet |
|---|---|
| `source` | `screen: <nom>` (ex. `screen: DP-1`), `screen: 2` (écrans numérotés à partir de 1), `window: <titre>` ou une partie du titre (`window: firefox`, casse ignorée) ; vide : l'écran principal |
| `active` | arrête la capture (le fil se termine, la dernière image reste affichée) |
| `cursor` | dessine le curseur de la souris dans l'image |
| `max_fps` | cadence maximale de capture, 1 à 240 images par seconde (30 par défaut) |
| `region_x`, `region_y`, `region_width`, `region_height` | partie capturée, en pixels de la source ; largeur ou hauteur 0 : jusqu'au bord |
| `fit` | remplir, tout montrer ou étirer dans la résolution du nœud |

Canaux (sortie `channels`) : `fps` (images capturées par seconde, mesurées) et `connected` (1 pendant la capture).

Résolution de choix d'une source (`projekt_video::screen::find_source`) : nom exact, puis identifiant système (`x11:0x3a00007`, `hwnd:0x1f04a2`, `monitor:DP-1`), puis numéro d'écran, puis nom contenant le texte ; sans préfixe, les écrans passent avant les fenêtres. Deux fenêtres de même titre deviennent `Terminal` et `Terminal (2)`.

Pour un agent : `describe_node` d'un `texture.screen_capture` renvoie dans `details.sources` chaque écran et chaque fenêtre avec la valeur exacte à écrire dans `source`, sa position et sa taille, et dans `details.platform_note` la limite de la plateforme (session Wayland).

## Fonctionnement

- La capture tourne sur un fil dédié (`projekt-screen-capture`). Le rendu prend la dernière image sans jamais attendre (verrou essayé, pas de file) : une image en retard est remplacée par la suivante.
- Changer la région, le curseur ou la cadence ne rouvre pas la source ; changer `source` la rouvre (l'ancien fil s'arrête de lui-même en moins d'une image).
- Les images arrivent en BGRA 8 bits et sont envoyées telles quelles au GPU (`Bgra8Unorm`, aucune conversion), puis une passe les dessine dans la sortie. La texture brute n'est recréée que si la taille capturée change (fenêtre redimensionnée, région modifiée) ; la sortie garde toujours la résolution du nœud.
- Source disparue (fenêtre fermée ou réduite, écran débranché) : erreur lisible sur le nœud, `connected` à 0, la dernière image reste affichée, et la source est recherchée chaque seconde ; la capture reprend seule quand elle revient (même titre).
- La liste des sources (`source_list`) est rafraîchie toutes les deux secondes par un fil de fond tant qu'on la lit, sans bloquer l'interface.

## Linux : X11 seulement

- Protocole X11 en Rust pur (`x11rb`, sans libxcb ni libX11 : aucune dépendance système). Écrans : moniteurs RandR (à défaut, tout l'écran X). Fenêtres : `_NET_CLIENT_LIST` du gestionnaire de fenêtres, titres `_NET_WM_NAME` ou `WM_NAME`.
- Image : `GetImage` par mémoire partagée MIT-SHM quand le serveur est local (mesuré : 2560x1600 à environ 180 images par seconde), sinon `GetImage` classique (serveur distant, `ssh -X`, bac à sable), bascule automatique.
- Curseur : image XFixes, mélangée sur le fil de capture.
- Fenêtres : capturées par leur propre identifiant X, donc même recouvertes **si un compositeur est actif** (cas des bureaux actuels). Sans compositeur, une fenêtre recouverte montre ce qui la recouvre, et une fenêtre en partie hors de l'écran donne une erreur (`BadMatch`) : capturer alors l'écran avec une région.
- Fenêtres réduites : absentes de la liste (X11 n'a pas leur image).
- Profondeurs : 24 et 32 bits par pixel (32 bits en mémoire). Les autres (16 bits, 30 bits) donnent une erreur claire.

### Wayland : non pris en charge

La voie Wayland (portail `xdg-desktop-portal` ScreenCast, puis flux PipeWire) **n'est pas implémentée** : elle demanderait la bibliothèque système libpipewire (liaison C, en-têtes de développement à la compilation) et un client D-Bus, et une boîte de dialogue du bureau à chaque ouverture. Conséquences dans une session Wayland :

- si XWayland tourne (cas général), la capture passe par X11 : seules les fenêtres XWayland sont listées et capturables, et l'écran capturé ne montre en général que le contenu XWayland (noir ou vide ailleurs, selon le compositeur). Le nœud l'indique dans son info ;
- sans XWayland (`DISPLAY` absent), le nœud affiche une erreur qui le dit clairement.

Contournement : ouvrir une session X11 (« GNOME sur Xorg », « Plasma (X11) »), ou faire tourner l'application à capturer sous XWayland.

## Windows

- Écrans : DXGI Desktop Duplication (`IDXGIOutput1::DuplicateOutput`), copie dans une texture de transit Direct3D 11 lue par le processeur. Une image n'est reprise que si le bureau a changé ; sinon la dernière est renvoyée. Duplication refusée (session Bureau à distance, trop de duplications ouvertes) : bascule sur GDI `BitBlt`.
- Fenêtres : GDI `PrintWindow` avec `PW_RENDERFULLCONTENT` (Windows 8.1 et plus), qui donne aussi le contenu des fenêtres dessinées par le GPU (navigateurs) même recouvertes. Les bordures invisibles de Windows 10 et 11 sont retirées. Fenêtres réduites, masquées (autres bureaux virtuels) et fenêtres outils : absentes de la liste.
- Curseur : `DrawIconEx` (la duplication DXGI ne le contient pas).
- Accès perdu (changement de mode, application plein écran exclusive, bureau sécurisé : UAC, écran de verrouillage) : la duplication est rouverte automatiquement.
- Limites : les positions et tailles sont en pixels physiques seulement si le processus est déclaré « DPI aware » (sinon Windows les met à l'échelle) ; écrans HDR capturés en 8 bits (BGRA) ; rotation d'écran non corrigée ; contenu protégé (DRM, certaines vidéos de navigateur) rendu noir par le système.
- Compilé et vérifié en `x86_64-pc-windows-gnu`, pas encore testé sur une machine Windows réelle.

## Tests

- `projekt-video` (`screen::tests`) : choix de la source, noms uniques, région, conversion des pixels (masques et ordre des octets), mélange du curseur, source virtuelle capturée puis perdue, arrêt du fil à la libération. Un test capture vraiment l'écran principal et s'ignore proprement s'il n'y a pas d'affichage.
- `projekt-engine` (`texture_screen_capture::tests`) : fenêtre virtuelle (`add_virtual_source`) jusqu'à la texture (couleurs BGRA, région, région hors source), source absente puis apparue, capture arrêtée. Ces tests masquent les vraies sources (`set_system_enabled(false)`) : ils ne dépendent pas de l'écran de la machine.
