# Médias des exemples v3

Ce dossier reçoit les vidéos lourdes utilisées par les exemples. Elles ne sont **pas versionnées** :
les dossiers `media/` sont ignorés par git (voir `.gitignore`), seul ce fichier est suivi.

## Vidéo UHD du Soleil (`soleil.mp4`)

Les exemples qui lisent une vidéo du Soleil attendent le fichier **`examples/v3/media/soleil.mp4`**
(chemin relatif au fichier projet : `media/soleil.mp4`).

Où la télécharger : la **NASA Scientific Visualization Studio** (https://svs.gsfc.nasa.gov),
catalogue des images du Soleil prises par le Solar Dynamics Observatory (SDO). Les productions
de la NASA sont dans le **domaine public** (hors mentions contraires sur la page de chaque
visualisation : vérifier la section « Credits » avant de redistribuer).

1. Chercher « Sun », « Solar Dynamics Observatory » ou « SDO » sur le site, ouvrir une
   visualisation (par exemple une vidéo « 4K » ou « UHD » du Soleil en ultraviolet extrême).
2. Dans la liste des fichiers, prendre une version **3840x2160** (`.mp4` H.264 ou HEVC) ; les
   versions « ProRes » (`.mov`) sont plus lourdes mais acceptées aussi.
3. La renommer en `soleil.mp4` (ou `soleil.mov` pour un ProRes, en adaptant le champ « Fichier
   vidéo » du nœud) et la poser dans ce dossier.

Formats lus par le nœud Vidéo : H.264 8 bits, HEVC 8 et 10 bits (décodage matériel NVDEC /
D3D11VA si possible), ProRes 422 / 4444 (décodage logiciel). Cadences 24, 25, 30 et 60 i/s,
rotation et proportions du conteneur respectées. Voir `docs/video-v3.md` pour les cadences
mesurées en UHD.

## Vidéo de remplacement

Sans téléchargement, une mire de test se génère avec ffmpeg :

```sh
ffmpeg -f lavfi -i testsrc2=size=3840x2160:rate=30 -t 10 -c:v libx264 -pix_fmt yuv420p soleil.mp4
```

## Vidéo de l'exemple `p2-showcase` (`p2-flux.mp4`)

L'exemple `p2-showcase.projekt` lit `media/p2-flux.mp4` pour le flux optique. Il se génère avec ffmpeg :

```sh
ffmpeg -f lavfi -i mandelbrot=size=640x360:rate=30 -t 6 -c:v libx264 -pix_fmt yuv420p p2-flux.mp4
```
