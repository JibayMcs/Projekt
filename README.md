# Projekt

Transforme un dessin imprimé en **tableau vivant** : un vidéoprojecteur éclaire chaque zone du dessin
(ciel, eau, pierres...) avec ses couleurs et ses effets animés, synchronisés à la musique.
Tout se règle à la main dans la console, ou en le demandant à une IA via MCP.

Le trait du dessin n'est jamais redessiné : on projette seulement de la lumière dans des zones
définies par un **masque**. La géométrie de l'œuvre reste donc exacte.

## Démarrer

```sh
npm install        # installe aussi le binaire Electron
npm run dev        # console + fenêtre projecteur
```

Si un second écran (le projecteur en HDMI) est branché, la sortie s'y ouvre en plein écran.
Sinon, elle s'ouvre dans une fenêtre.

Pour essayer : **Ouvrir** → `examples/demo/scene.projekt.json`.

## Fonctionnement

| Élément | Rôle |
|---|---|
| **Dessin** | Scan ou fichier source. Sert à l'aperçu et au calage, pas à la projection. |
| **Masque** | PNG de même cadrage : le canal rouge vaut l'index de la région (1 à 255, 0 = rien). |
| **Régions** | Par index du masque : une couleur unie, **l'image du dessin** ou un **média** (image, vidéo MP4/WebM en boucle, calé dans la région) teintés par la couleur (blanc = couleurs d'origine), et une opacité. Hors des régions : noir, ou l'image du dessin (*Hors calques*). Idéal pour projeter une version colorisée sur un print noir et blanc et n'en animer que certaines zones. |
| **Effets** | 14 effets intégrés, **empilables** (4 par région, dans l'ordre de la liste) : respiration, écoulement, rotation de teinte, scintillement, ondulation, vent, pixelisation, balayage lumineux, écriture, étincelles, trait vivant, pluie, éclairs, jour/nuit. Et des effets perso (voir plus bas). |
| **Modulations** | Relient un paramètre d'effet à une source : basses, médiums, aigus, attaques, LFO sinus, triangle, dents de scie, carré, hasard doux. |
| **Calage** | Onglet *Calage*, vu comme sur le mur. Mode *Déformation* : coins libres, milieux de bord pour étirer un côté, intérieur pour tout déplacer, grille 3x3 à 6x6 ; flèches = coin choisi, Ctrl+flèches = tout, + / − = taille. Orientation du projecteur (couché à 90° ou 270°, à l'envers, rétroprojection). Mode *Masques noirs* : zones noires et zone visible tracées sur l'image projetée, pour couper ce qui déborde sur un cadre. |
| **Sortie** | Luminosité, contraste et gamma du projecteur. |

La scène est un fichier JSON. Les ressources placées à côté sont enregistrées en chemins relatifs :
un dossier de scène peut se partager tel quel. La scène courante est aussi enregistrée automatiquement
et rechargée au lancement, calage compris.

## Table à calque (onglet Calques)

Pour construire les masques à la main, à la tablette graphique (Wacom) ou à la souris, en regardant le mur :

- le dessin sert de **fond de référence** dans la console, il n'est **pas projeté** ;
- sur le mur, on voit les calques et une **croix de visée** qui suit le stylo ;
- les autres calques sont atténués sur le mur pour voir ce qu'on peint.

| Outil | Touche | Rôle |
|---|---|---|
| Pinceau | B | Peint le calque ; la pression du stylo règle la taille. Alt : efface. |
| Gomme | E | Efface le calque courant (le bout gomme du stylo aussi). |
| Contour | L | Contour à main levée, rempli au relâché. Alt : retire. |
| Polygone | P | Un clic par sommet ; double-clic ou Entrée pour fermer. |
| Pot | G | Remplit la zone cliquée, arrêtée par le trait du dessin, par les contours Canny ou par les calques. |

**Calques exclusifs** : un pixel n'appartient qu'à un calque, peindre un calque le retire des autres.
*Protéger les autres calques* fait l'inverse : on ne peint que dans le vide. *Remplir le reste* donne au
calque courant tout ce qui n'est à personne. `[` et `]` changent la taille, molette pour zoomer, Espace
ou clic molette pour se déplacer, Ctrl+Z pour annuler un trait.

**Feuille blanche** : sans aucun dessin numérique, on part d'une feuille vierge (A4/A3, carré, 16:9 ou
proportions du projecteur) et on construit ses formes directement sur le mur, à la MadMapper.

Tout est enregistré automatiquement dans `mask.png` et `masks/<calque>.png`, les mêmes fichiers que
ceux du MCP : on peut alterner masquage par l'IA et retouche au stylo.

## Lettrages animés

Un calque posé sur les lettres (pot de peinture dans l'intérieur des lettres, ou contour autour du titre),
en *Image du dessin* ou en couleur, puis :

- **Écriture** : le lettrage apparaît dans un sens, reste affiché, puis recommence ;
- **Balayage lumineux** : un reflet traverse les lettres, puis une pause ;
- **Étincelles** : un lettrage doré qui scintille.

## Effets perso (modules)

Chaque effet est un module : des paramètres bornés et un peu de GLSL. Pour en ajouter un, déposer un
fichier JSON dans le dossier `effets` des données de l'application (`~/.config/Projekt/effets` sous Linux) :
il est chargé aussitôt, sans redémarrer, et apparaît dans la liste des effets. Exemple : `examples/effets/aurore.json`.

```json
{
  "type": "aurore",
  "label": "Aurore",
  "params": { "speed": { "default": 0.2, "min": 0, "max": 2 } },
  "color": "float n = fbm(vec2(ruv.x * 3.0 + uTime * p[0], ruv.y));\nreturn c * mix(vec3(0.2, 1.0, 0.6), vec3(0.6, 0.3, 1.0), n);"
}
```

- `color` : corps de `vec3 f(vec3 c, vec2 uv, vec2 ruv, float p[7])`, renvoie la couleur ;
- `uv` : corps de `vec2 f(vec2 uv, vec2 ruv, float p[7])`, renvoie où lire l'image (déformations) ;
- `glsl` (facultatif) : code global placé avant les corps, pour déclarer des fonctions utilitaires
  (une scène 3D en lancer de rayons par exemple) ; préfixer les noms par le type de l'effet ;
- `uv` est la position dans le dessin (y vers le haut), `ruv` la position dans la boîte de la région (y vers le bas),
  `p[i]` les paramètres dans l'ordre ;
- disponibles : `uTime`, `uDrawingSize`, `gFlat`, `image(uv)`, `lum(rgb)`, `hash`, `noise`, `fbm`, `hueRotate`.

Un module dont le GLSL ne compile pas est écarté et signalé, sans bloquer le rendu. Claude peut aussi
écrire des effets avec l'outil MCP `create_effect` : le shader est compilé dans l'application avant
d'être installé, et l'erreur du compilateur lui est renvoyée sinon.

## Piloter avec Claude (MCP)

L'application doit être lancée. Le serveur MCP s'y connecte en local (`ws://127.0.0.1:47800`,
modifiable avec `PROJEKT_PORT`).

**Claude Code**, depuis la racine du dépôt :

```sh
claude mcp add projekt -- node "$PWD/packages/mcp/src/index.ts"
```

**Claude Desktop**, dans `claude_desktop_config.json` :

```json
{
  "mcpServers": {
    "projekt": { "command": "node", "args": ["/chemin/vers/Projekt/packages/mcp/src/index.ts"] }
  }
}
```

Outils de scène : `describe_capabilities`, `get_scene`, `snapshot` (l'IA voit le rendu), `capture_app`, `set_assets`,
`set_palette`, `set_region`, `set_effect`, `set_modulation`, `set_output`, `set_calibration`,
`apply_ops` (lot atomique), `undo`, `redo`, `save_scene`, `load_scene`, `create_effect`, `remove_effect_module`.
Chaque appel de l'IA s'annule en une fois avec Ctrl+Z dans la console.

## Piloter depuis Ableton (Projekt Link)

Le plugin VST3 **Projekt Link** envoie depuis Ableton les notes, des macros automatisables, le niveau de piste
et le transport vers Projekt (OSC sur UDP, port 47810 par défaut, `PROJEKT_LINK_PORT` pour en changer).
Installation du plugin : [plugins/projekt-link/README.md](plugins/projekt-link/README.md). Protocole complet :
[docs/projekt-link.md](docs/projekt-link.md).

Chaque instance du plugin a un **slot** (1 à 16) : l'identité de la piste. Dans la console, la section
**Ableton** du panneau montre en direct la connexion, le transport, et pour chaque slot actif son niveau, ses
macros et ses dernières notes. Le nom d'un slot (« Kick », « Basse »...) se saisit à cet endroit et s'enregistre
dans la scène.

Sources de modulation, à choisir dans la modulation d'un effet :

| Source | Valeur | Réglages |
|---|---|---|
| Ableton - Macro | la macro, de 0 à 1 | slot, macro 1-8 |
| Ableton - Niveau de piste | le niveau audio de la piste | slot |
| Ableton - Note (enveloppe) | monte à l'attaque, tient, redescend au relâchement | slot, note (-1 = toutes), attack, release |
| Ableton - Note (impulsion) | vélocité à chaque note, puis décroît | slot, note, release |
| Ableton - Temps | phase dans la noire (0 à 1) | - |
| Ableton - Mesure | phase dans la mesure (0 à 1) | - |
| Ableton - Pulsation | 1 à chaque temps, puis décroît | release |

Tous ont aussi la quantité et le lissage. Le bouton **Apprendre** attend la prochaine note jouée (ou la
prochaine macro bougée) dans Ableton et règle tout seul le slot et la note (ou la macro).

Exemples :

1. **Kick -> flash** : mettre Projekt Link Notes sur la piste du kick (slot 1, nommé « Kick »). Sur un effet de
   lumière, choisir « Ableton - Note (impulsion) », cliquer sur **Apprendre**, jouer le kick, puis régler le
   release vers 0,2 s et la quantité sur le paramètre d'intensité.
2. **Macro automatisée -> paramètre d'effet** : sur une piste, charger Projekt Link FX (slot 2) et automatiser
   sa macro 1 dans Ableton. Sur l'effet, choisir « Ableton - Macro », slot 2, macro 1, et la cible : le paramètre
   suit la courbe d'automation, avec un peu de lissage pour adoucir les paliers.

### Pilotage depuis Ableton : plugin Master, table des scènes, capture

Le plugin **Projekt Link Master** se pose une seule fois sur la piste Master d'Ableton (contrat : `docs/projekt-link.md`,
« Version 2 »). Ses paramètres sont automatisables dans l'arrangement :

- **Scène** (0 à 16) : charge la scène du numéro choisi dans la **table des scènes** (0 ne change rien).
- **Noir** (0 à 1) : fondu au noir de la sortie projecteur et de l'aperçu. C'est un réglage de séance, il n'est pas enregistré dans la scène.
- **Capture** : armée, Projekt enregistre tout tant que le transport joue.

Le Master peut aussi ouvrir ou fermer la sortie projecteur en plein écran (sur l'écran choisi dans la console) et lancer
l'export du clip (voir « Export du clip » plus bas). Projekt renvoie au Master un
`status` (scène, état de la capture, avancement de l'export, dernier message) à chaque changement.

**Table des scènes** : section **Ableton** de la console. Pour chacun des 16 numéros, **Courante** associe la scène
ouverte (enregistrée au besoin), **Fichier** en choisit une autre. La table est dans `scenes-table.json`, dans le dossier de
données de Projekt (`~/.config/Projekt` sous Linux, `%APPDATA%\Projekt` sous Windows). Un numéro sans scène ne fait rien :
le message de status le dit au plugin.

**Capture** : une fois armée (paramètre du Master ou bouton **Armer** de la console), elle démarre au premier transport en
lecture et s'arrête à l'arrêt. Chaque capture est un dossier `captures/<date-heure>/` du dossier de données :

- `audio.wav` : le son du master, PCM 16 bits, placé selon la position envoyée par le plugin (silence si un bloc manque) ;
- `events.jsonl` : tous les messages reçus, avec `t` en secondes sur l'horloge de l'audio ;
- `capture.json` : métadonnées (début, tempo, durée, scène) ;
- `scene.json` : copie de la scène au départ.

Sans plugin Master, la capture reste valide : il n'y a pas d'audio et `t` suit le transport. La console liste les captures
(date, durée) avec les boutons **Exporter** et **Supprimer**. Côté Claude, les outils MCP `capture_status` et `list_captures` donnent l'état et la liste, et
`describe_capabilities` indique la table des scènes. Pour tester sans Ableton : `node scripts/link-send.ts master 10` simule le
Master (commandes, 10 s de sinus) et affiche les `status` reçus.

### Export du clip

Une capture se rend en clip **MP4** image par image, hors temps réel : pour l'image i (`t = i / fps`), Projekt rejoue
`events.jsonl` jusqu'à `t` (notes, macros, transport, et aussi les commandes **Scène** et **Noir** du Master), l'horloge des
effets vaut `t`, l'audio de `audio.wav` est analysé à cet instant pour les modulations `audio.*`, et l'image est rendue comme la
sortie projecteur **sans calage** (ni déformation ni masques noirs), sur fond noir. Le clip dure exactement l'audio.

- **Depuis Ableton** : commande `export` du Master (défaut 3840x2160, 60 i/s), `export_cancel` pour l'arrêter. L'export porte
  sur la dernière capture ; l'avancement (0 à 1) et le message partent dans `/projekt/status`.
- **Depuis la console** : section **Ableton**, choisir la taille (4K ou 1080p, 60 ou 30 i/s) puis **Exporter** à côté d'une
  capture. L'avancement s'affiche en haut de la section, **Annuler l'export** l'arrête.

Le fichier `Projekt-<scène>-<date de la capture>.mp4` arrive dans le dossier **Vidéos** de l'utilisateur
(`PROJEKT_EXPORT_DIR` pour un autre dossier). Il est écrit sous un nom temporaire `.part` et renommé à la fin : une annulation
ou une erreur arrête ffmpeg et ne laisse aucun fichier partiel. Encodage : H.264 yuv420p (BT.709) par **NVENC** si la carte
le permet (test rapide au premier export), sinon **libx264** (preset medium, crf 16) ; audio AAC 320 kb/s ; `+faststart`.
`PROJEKT_EXPORT_ENCODER=libx264` ou `h264_nvenc` force l'encodeur.

**ffmpeg** est pris dans cet ordre : variable `PROJEKT_FFMPEG` (chemin du binaire), ffmpeg **embarqué** dans le paquet
(`resources/ffmpeg`, téléchargé par `scripts/fetch-ffmpeg.sh` lors de `npm run dist:linux` et `npm run dist:win` : builds
statiques GPL de BtbN, avec libx264 et NVENC), puis le `ffmpeg` du PATH. En développement, `bash scripts/fetch-ffmpeg.sh linux`
place le binaire embarqué dans `packages/app/vendor/ffmpeg` ; sans lui, c'est celui du système.

Limites : une vidéo utilisée comme média de région est lue en temps réel pendant l'export, elle n'est donc pas calée sur le
clip ; la taille est arrondie à des valeurs paires (yuv420p).

**Contrôle de bout en bout** (Linux, ffmpeg et ffprobe installés) : `bash scripts/e2e-export.sh` construit l'app, la lance
(Electron sans bac à sable, fenêtres cachées, dossier de données temporaire, ports libres), produit une capture de 10 s avec le
Master simulé et la scène `examples/demo`, lance un export par `/projekt/control` puis l'annule (aucun fichier ne doit rester),
relance l'export en 1920x1080 30 i/s suivi dans `/projekt/status`, puis vérifie le MP4 avec ffprobe : flux h264 et aac,
durée à 0,1 s près de l'audio, nombre d'images = durée x fps, `+faststart`, image non noire. Variables : `E2E_SKIP_BUILD=1`,
`E2E_SECONDS`, `E2E_SIZE` (`1920x1080`), `E2E_FPS`, `E2E_KEEP=1` (garde le dossier temporaire), `PROJEKT_EXPORT_ENCODER`.
Sans écran, il passe par `xvfb-run`. Pour un export automatique sans Master : `PROJEKT_EXPORT_ON_CAPTURE=1920x1080@30` exporte
chaque capture dès sa fin, et `PROJEKT_EXPORT_QUIT=1` fait quitter Projekt à la fin d'un export (code 0 si réussi, 1 sinon).

## Préparer un dessin et le masquer (MCP)

Demande simplement à Claude : « importe ~/Images/mon-dessin.webp et prépare les régions ciel, eau, tours... ».

| Outil | Rôle |
|---|---|
| `import_drawing` | Crée un projet (copie normalisée du dessin, scène neuve), extrait le trait et numérote les zones fermées (A1, A2...). |
| `view_drawing` | Vue du dessin ou d'un détail zoomé, avec grille de coordonnées, régions ou candidats superposés. |
| `find_areas` | Zones fermées d'une partie du dessin : ce qu'un pot de peinture remplirait. |
| `segment` | Crée un masque candidat : `areas`, `fill`, `sam` (IA, depuis une boîte et des points), `polygon`, `box`. |
| `edit_candidate` | Agrandir, rétrécir, lisser, boucher, réunir, soustraire, intersecter. |
| `assign_region` | Affecte un candidat à une région (remplacer, ajouter, retrancher). |
| `remove_region`, `rebuild_mask` | Supprimer une région ; relire les masques retouchés à la main. |

**Recalage sur le trait.** Toute sélection approximative (SAM, polygone) est recalée sur les zones fermées
du dessin : chaque zone est prise entière ou laissée, si bien que les bords du masque suivent exactement
le trait de l'artiste. Une laisse empêche le masque de fuir par une brèche du trait.

**Retouche à la main.** Chaque région a son masque dans `masks/<région>.png` (blanc = dans la région).
On peut le reprendre dans Krita, GIMP ou Photoshop, puis demander `rebuild_mask` : la carte d'index
`mask.png` est recomposée et l'application se met à jour.

Limites connues : deux zones hachurées qui se touchent (eau et mur de quai) ne se séparent pas au recalage,
il faut un polygone précis, SAM ou une retouche. SAM télécharge son modèle au premier usage
(`Xenova/sam-vit-base`, environ 360 Mo, dans `~/.cache/projekt/models` ; voir `PROJEKT_SAM_MODEL` et `PROJEKT_MODELS_DIR`).

Un projet ressemble à ceci :

```
mon-dessin-projekt/
  scene.projekt.json
  print.png        dessin normalisé
  mask.png         carte d'index (générée)
  masks/ciel.png   un masque par région
```

## Architecture

```
packages/
  core/     format de scène (Zod), catalogue d'effets, opérations, store annulable, modulations
  render/   moteur Three.js : passe régions/effets, passe calage (homographie) + réglages de sortie
  audio/    analyse Web Audio : bandes, énergie, attaques, normalisation adaptative
  vision/   analyse du trait, Canny, zones fermées, SAM local, recalage, masques, vues annotées
            (`@projekt/vision/pure` : la partie sans Node, utilisée par la console)
  mcp/      serveur MCP stdio : outils de scène relayés vers l'application, outils de masquage
  app/      Electron : processus principal (store, pont MCP), console, fenêtre projecteur
```

La scène vit dans le processus principal. La console, la sortie projecteur et l'IA envoient toutes des
**opérations** au même store : il n'y a qu'une source de vérité et un seul historique d'annulation.

Développement : `PROJEKT_PORT` et `PROJEKT_USER_DATA` lancent une instance séparée, `PROJEKT_WINDOWED=1` garde la sortie dans une fenêtre ; `PROJEKT_DEBUG=1`
autorise le pont à exécuter du JavaScript dans la console (tests automatisés de l'interface).

Les paquets exportent directement leurs sources TypeScript. Node ≥ 22.18 exécute le serveur MCP sans étape
de compilation.

## Rappel sur la projection

Un projecteur **ajoute** de la lumière : il ne peut pas rendre le papier plus sombre que l'éclairage de la pièce.
Une région noire signifie « pas de lumière ». Les ambiances sombres demandent une pièce sombre.

## Licence

MIT
