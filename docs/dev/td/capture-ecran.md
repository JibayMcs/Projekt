# Capture d'écran ou de fenêtre

Équivalent du Screen Grab TOP de TouchDesigner : `texture.screen_capture` (Capture d'écran) donne en direct l'image d'un écran ou d'une fenêtre (navigateur, autre logiciel) comme texture.

## Paramètres

| Paramètre | Effet |
|---|---|
| `source` | `screen: <nom>` (ex. `screen: DP-1`), `screen: 2` (écrans numérotés à partir de 1), `window: <titre>` ou une partie du titre (`window: firefox`, casse ignorée) ; sous Linux `portal` ou `portal: <étiquette>` (choix dans la fenêtre du système, voir plus bas) ; vide : l'écran principal (session Wayland : comme `portal`) |
| `active` | arrête la capture (le fil se termine, la dernière image reste affichée) |
| `cursor` | dessine le curseur de la souris dans l'image |
| `max_fps` | cadence maximale de capture, 1 à 240 images par seconde (30 par défaut) |
| `region_x`, `region_y`, `region_width`, `region_height` | partie capturée, en pixels de la source ; largeur ou hauteur 0 : jusqu'au bord |
| `fit` | remplir, tout montrer ou étirer dans la résolution du nœud |

Canaux (sortie `channels`) : `fps` (images capturées par seconde, mesurées) et `connected` (1 pendant la capture).

Résolution de choix d'une source (`projekt_video::screen::find_source`) : nom exact, puis identifiant système (`x11:0x3a00007`, `hwnd:0x1f04a2`, `monitor:DP-1`), puis numéro d'écran, puis nom contenant le texte ; sans préfixe, les écrans passent avant les fenêtres. Deux fenêtres de même titre deviennent `Terminal` et `Terminal (2)`.

Pour un agent : `describe_node` d'un `texture.screen_capture` renvoie dans `details.sources` chaque écran et chaque fenêtre avec la valeur exacte à écrire dans `source`, sa position et sa taille, et dans `details.platform_note` la particularité de la plateforme (session Wayland). La source `portal` n'est pas dans la liste : ce qu'elle montre est choisi par l'utilisateur, jamais par l'agent.

## Fonctionnement

- La capture tourne sur un fil dédié (`projekt-screen-capture`). Le rendu prend la dernière image sans jamais attendre (verrou essayé, pas de file) : une image en retard est remplacée par la suivante.
- Changer la région, le curseur ou la cadence ne rouvre pas la source ; changer `source` la rouvre (l'ancien fil s'arrête de lui-même en moins d'une image).
- Les images arrivent en BGRA 8 bits et sont envoyées telles quelles au GPU (`Bgra8Unorm`, aucune conversion), puis une passe les dessine dans la sortie. La texture brute n'est recréée que si la taille capturée change (fenêtre redimensionnée, région modifiée) ; la sortie garde toujours la résolution du nœud.
- Source disparue (fenêtre fermée ou réduite, écran débranché) : erreur lisible sur le nœud, `connected` à 0, la dernière image reste affichée, et la source est recherchée chaque seconde ; la capture reprend seule quand elle revient (même titre).
- La liste des sources (`source_list`) est rafraîchie toutes les deux secondes par un fil de fond tant qu'on la lit, sans bloquer l'interface.

## Linux : session X11

- Protocole X11 en Rust pur (`x11rb`, sans libxcb ni libX11 : aucune dépendance système). Écrans : moniteurs RandR (à défaut, tout l'écran X). Fenêtres : `_NET_CLIENT_LIST` du gestionnaire de fenêtres, titres `_NET_WM_NAME` ou `WM_NAME`.
- Image : `GetImage` par mémoire partagée MIT-SHM quand le serveur est local (mesuré : 2560x1600 à environ 180 images par seconde), sinon `GetImage` classique (serveur distant, `ssh -X`, bac à sable), bascule automatique.
- Curseur : image XFixes, mélangée sur le fil de capture.
- Fenêtres : capturées par leur propre identifiant X, donc même recouvertes **si un compositeur est actif** (cas des bureaux actuels). Sans compositeur, une fenêtre recouverte montre ce qui la recouvre, et une fenêtre en partie hors de l'écran donne une erreur (`BadMatch`) : capturer alors l'écran avec une région.
- Fenêtres réduites : absentes de la liste (X11 n'a pas leur image).
- Profondeurs : 24 et 32 bits par pixel (32 bits en mémoire). Les autres (16 bits, 30 bits) donnent une erreur claire.

## Linux : portail du bureau et PipeWire (Wayland, source `portal`)

Une session Wayland ne laisse aucune application lire l'écran : il faut passer par le portail `xdg-desktop-portal` (interface ScreenCast), qui montre une fenêtre du système où l'utilisateur choisit quoi partager, puis lire un flux PipeWire. Code : `crates/projekt-video/src/screen/portal/`.

### Quelle voie pour quelle source

| `source` | Session X11 | Session Wayland |
|---|---|---|
| vide | X11, écran principal | portail (même choix que `portal`) |
| `screen: X` | X11 | portail, écrans seulement ; le nom sert d'étiquette, le choix se fait dans la fenêtre du système |
| `window: X` | X11 | X11 : fenêtres XWayland seulement |
| nom sans préfixe | X11 | XWayland ; si le nom désigne un écran, portail |
| `portal`, `portal: <étiquette>` | portail (GNOME et d'autres le proposent aussi sous X11) | portail |

Une fenêtre dont le titre est « portal » se capture avec `window: portal`.

### Consentement

- La fenêtre du système s'ouvre à l'activation du nœud, **une fois**. Un refus, un partage arrêté depuis le bureau ou un flux coupé après l'accord sont définitifs : l'erreur reste sur le nœud, rien n'est relancé, même si le nœud est reconstruit. Pour que la question soit reposée : désactiver puis réactiver `active`, ou changer `source`.
- La demande part une demi-seconde après le dernier changement de `source` : taper une étiquette n'ouvre pas une fenêtre par lettre.
- Une seule fenêtre à la fois dans tout Projekt. Les nœuds de même source partagent une seule session (une question, un flux) ; une autre étiquette (`portal: 2`) est un autre choix.
- Supprimer ou arrêter le nœud pendant que la fenêtre est ouverte ferme la demande (`Request.Close`). Ce n'est pas un refus.
- Le jeton de restauration est gardé dans la configuration de l'utilisateur, `~/.config/projekt/screen-portal.json` (lisible par lui seul), par source ; **jamais dans le `.projekt`**. Au lancement suivant, le bureau redonne la même source sans question (portail version 4 et plus). Un jeton sert une fois et est remplacé à chaque ouverture ; un refus l'efface. Pour choisir autre chose avec la même source : supprimer sa ligne du fichier, ou changer d'étiquette.

### Bibliothèques

- **Aucun lien dur** : `libpipewire-0.3.so.0` est chargée à l'exécution (`libloading`) à la première ouverture, avant de poser la question. Absente ou incomplète : erreur lisible sur le nœud, Projekt démarre et le reste marche. `ldd` ne la montre pas. La crate `pipewire` a été écartée parce qu'elle lie la bibliothèque et demande bindgen ; les vingt fonctions utilisées, les quelques structures de l'ABI stable et les pods de négociation sont écrits à la main (`pipewire.rs`, `pod.rs`).
- D-Bus : `zbus` directement, déjà présente par rfd et ashpd, sur son propre fil (`async-io`, sans tokio). `ashpd` 0.11 n'est pas utilisée ici : son `start()` ne rend la main qu'après la réponse de l'utilisateur et cache la demande, on ne pourrait donc pas fermer la fenêtre du système quand le nœud disparaît.
- Aucun paquet de plus à la compilation. À l'exécution : `libpipewire-0.3`, `xdg-desktop-portal` et le module du bureau (`-gnome`, `-kde`, `-wlr`, `-hyprland`).

### Images

- Portail attendu sur le fil de capture, PipeWire sur le sien (`pw_thread_loop`). Le rendu prend la dernière image sans attendre, comme par X11.
- Formats : BGRx, BGRA, RGBx, RGBA, par mémoire partagée (MemFd). Le pas de ligne, le recadrage (`VideoCrop`, fenêtres envoyées dans un tampon plus grand) et le changement de taille en route sont gérés.
- Le bureau n'envoie une image que si quelque chose change : sur un écran immobile, le canal `fps` tombe à 0 et `connected` reste à 1.
- Curseur : demandé à part (métadonnées) et dessiné par Projekt, le réglage agit donc tout de suite. Si le bureau ne sait pas faire (wlroots), il le dessine ou non lui-même : le réglage ne compte alors qu'à l'ouverture de la session.
- **DMA-BUF non pris en charge** : aucun modificateur n'est proposé, le bureau doit donc envoyer de la mémoire partagée. Il faudrait importer le tampon dans wgpu (Vulkan, modificateurs, synchronisation, cas de deux GPU). Un bureau qui n'offrirait que DMA-BUF donne l'erreur « no more input formats ». Coût : une copie par le processeur, comme par X11.
- Rotation d'écran (`VideoTransform`) non corrigée. Formats 10 bits et HDR non proposés.

### Essais

Fait, **sans session Wayland** :

- tests automatiques sans bureau (voir « Tests ») ;
- essai isolé sur ce poste (X11, PipeWire 1.6.10) : vrai démon PipeWire et WirePlumber privés, source vidéo GStreamer et faux portail sur un bus D-Bus privé. Les quatre formats donnent les bonnes couleurs à 30 images par seconde, le jeton est repris d'un lancement à l'autre, la coupure de la source et un format non proposé (I420) donnent une erreur sans nouvelle demande.

**Reste à essayer, rien de tout cela n'a été vérifié :**

- la vraie fenêtre du système sous GNOME en session X11 (`source` = `portal`) ;
- une vraie session Wayland : GNOME, KDE Plasma, Sway ou Hyprland ;
- la reprise par le jeton avec un vrai portail, après redémarrage de Projekt puis de la session ;
- le refus, l'arrêt du partage depuis le bureau, la fermeture de la fenêtre du système quand le nœud est supprimé ;
- le curseur (position, point chaud, échelle fractionnaire), une fenêtre recadrée ou redimensionnée, un écran tourné ;
- la cadence et la charge en 2560x1600 et en 4K ;
- le lancement de Projekt sur une machine réellement sans libpipewire (le chargement absent n'est couvert que par un test et par `ldd`) ;
- Projekt en Flatpak ou Snap.

Outil d'essai hors de Projekt : `cargo run -p projekt-video --example screen_probe -- "portal" 10 image.png` (états, cadence, dernière image).

## Windows

- Écrans : DXGI Desktop Duplication (`IDXGIOutput1::DuplicateOutput`), copie dans une texture de transit Direct3D 11 lue par le processeur. Une image n'est reprise que si le bureau a changé ; sinon la dernière est renvoyée. Duplication refusée (session Bureau à distance, trop de duplications ouvertes) : bascule sur GDI `BitBlt`.
- Fenêtres : GDI `PrintWindow` avec `PW_RENDERFULLCONTENT` (Windows 8.1 et plus), qui donne aussi le contenu des fenêtres dessinées par le GPU (navigateurs) même recouvertes. Les bordures invisibles de Windows 10 et 11 sont retirées. Fenêtres réduites, masquées (autres bureaux virtuels) et fenêtres outils : absentes de la liste.
- Curseur : `DrawIconEx` (la duplication DXGI ne le contient pas).
- Accès perdu (changement de mode, application plein écran exclusive, bureau sécurisé : UAC, écran de verrouillage) : la duplication est rouverte automatiquement.
- Limites : les positions et tailles sont en pixels physiques seulement si le processus est déclaré « DPI aware » (sinon Windows les met à l'échelle) ; écrans HDR capturés en 8 bits (BGRA) ; rotation d'écran non corrigée ; contenu protégé (DRM, certaines vidéos de navigateur) rendu noir par le système.
- Compilé et vérifié en `x86_64-pc-windows-gnu`, pas encore testé sur une machine Windows réelle.

## Tests

- `projekt-video` (`screen::tests`) : choix de la source, noms uniques, région, conversion des pixels (masques et ordre des octets), mélange du curseur, source virtuelle capturée puis perdue, arrêt du fil à la libération. Un test capture vraiment l'écran principal et s'ignore proprement s'il n'y a pas d'affichage ou si la session est Wayland (aucun test n'ouvre la fenêtre du système).
- `projekt-video` (`screen::portal`) : faux portail par une paire de sockets (accord, refus, échec, arrêt pendant la question, fin de session, version ancienne, portail absent), négociation des formats, conversion avec pas de ligne et recadrage, curseur, bibliothèque absente, jetons, partage d'une session, refus et coupure sans relance.
- `projekt-engine` (`texture_screen_capture::tests`) : fenêtre virtuelle (`add_virtual_source`) jusqu'à la texture (couleurs BGRA, région, région hors source), source absente puis apparue, capture arrêtée, source `portal` refusée sans question quand le système est masqué. Ces tests masquent les vraies sources (`set_system_enabled(false)`) : ils ne dépendent pas de l'écran de la machine.
