# Décodage vidéo matériel de Projekt v3 : essai

Essai technique du risque principal de la v3 : décoder de la vidéo 1080p / 4K à 60 i/s avec
l'accélération matérielle, sous Linux et sous Windows (compilation croisée depuis Linux).

## Ce qui a été construit

| Élément | Rôle |
| --- | --- |
| `scripts/ffmpeg-dev.sh linux\|linux-lgpl\|win\|win-gpl` | Télécharge le build partagé BtbN dans `~/.cache/projekt/ffmpeg-dev/<dossier>/build`, idempotent, affiche `FFMPEG_DIR`, `PKG_CONFIG_PATH`, `LD_LIBRARY_PATH`. Les builds `linux-lgpl` et `win` (ceux livrés) sont épinglés, voir plus bas. |
| `crates/projekt-video` | Types toujours disponibles (`VideoFrame`, `HwBackend`, `FrameFormat`, `VideoError`). Avec la feature `ffmpeg` (désactivée par défaut) : `VideoDecoder`. |
| `projekt-video-probe` | Sonde en ligne de commande (feature `ffmpeg`) : `projekt-video-probe <fichier> [--hw auto\|cuda\|d3d11va\|vaapi\|aucun] [--images N] [--sortie rgba\|nv12]`. |
| `scripts/video-probe.sh` | Prépare tout, génère les vidéos, lance la sonde sous Linux puis sous Wine. Résultats bruts dans `~/.cache/projekt/video-test/resultats/`. |

Versions : **ffmpeg-next 9.1.0 / ffmpeg-sys-next 9.1.1 sont compatibles FFmpeg 8.1** (build BtbN
n8.1, libavcodec 62, aucun besoin de retomber sur n7.1). La feature `ffmpeg` est désactivée par
défaut : `cargo build --workspace` passe sans ffmpeg installé. Pour l'activer :

```sh
eval "$(bash scripts/ffmpeg-dev.sh linux)"
cargo build --release -p projekt-video --features ffmpeg --bin projekt-video-probe
```

### Provenance de l'archive (risque accepté)

Les builds livrés (`linux-lgpl` pour l'archive Linux, `win` pour la version Windows) ne suivent
pas le tag `latest`, qui change sans changer de nom. Ils sont épinglés dans
`scripts/ffmpeg-versions.env` : une release datée de BtbN, le nom de chaque archive et son
SHA-256. Le script refuse toute archive dont l'empreinte diffère (l'archive est alors supprimée),
y compris une archive déjà présente dans le cache. Pour changer de version, on modifie ce fichier
après avoir téléchargé les archives et relevé leurs empreintes.

Les builds `linux` et `win-gpl` (essais) suivent toujours `latest` : leur SHA-256 est affiché, et
on peut le fixer à la main avec `PROJEKT_FFMPEG_SHA256`.

```sh
PROJEKT_FFMPEG_SHA256=<empreinte> eval "$(bash scripts/ffmpeg-dev.sh linux)"
```

Le téléchargement lui-même n'est pas signé : l'empreinte vaut ce que vaut l'archive dont elle a
été relevée. Les empreintes de `ffmpeg-versions.env` ont été relevées sur les archives de la
release mensuelle `autobuild-2026-11-30-12-45` et concordent avec le champ « digest » de l'API GitHub
(les releases quotidiennes de BtbN disparaissent au bout de quelques semaines : toujours épingler
une release de fin de mois).

### Chaîne de décodage

`av_hwdevice_ctx_create` (CUDA, D3D11VA ou VAAPI) -> contexte codec avec `hw_device_ctx` et un
callback `get_format` qui n'accepte que le format matériel voulu -> décodage de la première image
pour valider l'accélérateur -> `av_hwframe_transfer_data` (GPU vers mémoire, NV12) -> NV12 compact.
En logiciel, les 8 bits 4:2:0 (YUV420P, YUVJ420P) sont réarrangés en NV12 (plan Y, puis U et V
intercalés) sans conversion de couleur ; les formats larges sont empaquetés en `Yuv16` ; swscale
ne sert qu'à la sortie RGBA, réservée aux usages CPU explicites (sonde, tests). Si la création du périphérique, le support du codec, `get_format` ou le
premier décodage échoue, le décodeur retombe sur le logiciel (threads d'images et de tranches) et
l'écrit dans `StreamInfo::notes` ; la sonde l'affiche (`utilisé : aucun`, `note : ...`). `Auto`
essaie CUDA puis VAAPI sous Linux, D3D11VA puis CUDA sous Windows, puis le logiciel.

## Résultats

Machine : RTX 4070 Laptop (pilote 595.99), 32 threads CPU, Linux. Vidéos `testsrc2` de 10 s à 60 i/s
(600 images) : H.264 1080p, HEVC 1080p, H.264 4K. Sonde compilée en `--release`, sortie RGBA.
Les trois colonnes sont des cadences en images/s sur 600 images : **décodage seul** (l'image
reste sur le GPU), **+ transfert** vers la mémoire système, **+ conversion** swscale en RGBA.
Une seule mesure par cellule, machine partagée avec d'autres tâches : l'ordre de grandeur compte,
pas les unités (la conversion varie du simple au triple d'un passage à l'autre).

### Linux natif

| Accélérateur demandé / utilisé | Vidéo | Décodage | + transfert | + conversion RGBA |
| --- | --- | ---: | ---: | ---: |
| cuda / **cuda (NVDEC)** | H.264 1080p | 758 | 558 | 37 à 109 |
| cuda / **cuda (NVDEC)** | HEVC 1080p | 824 | 520 | 83 à 110 |
| cuda / **cuda (NVDEC)** | H.264 4K | 226 | 147 | 17 à 29 |
| vaapi / aucun (repli) | toutes | voir logiciel | | |
| aucun (logiciel) | H.264 1080p | 2118 | 2074 | 191 |
| aucun (logiciel) | HEVC 1080p | 401 | 467 | 152 |
| aucun (logiciel) | H.264 4K | 530 | 509 | 147 |

Avec sortie NV12 (sans swscale), mesure complémentaire : cuda H.264 1080p 688 i/s, logiciel
H.264 1080p 477 i/s ; cuda H.264 4K 42 i/s, logiciel H.264 4K 97 i/s (voir remarques).

### Sous Wine 9.0 (sonde `.exe` compilée pour `x86_64-pc-windows-gnu`)

| Accélérateur demandé | Résultat | Cause |
| --- | --- | --- |
| d3d11va | **échec, repli logiciel** | `av_hwdevice_ctx_create` : « Unknown error occurred » |
| cuda | **échec, repli logiciel** | `av_hwdevice_ctx_create` : « Operation not permitted » |
| aucun | fonctionne | H.264 1080p 1650 i/s, HEVC 1080p 415, H.264 4K 439 (décodage seul) |

Le repli logiciel fonctionne comme prévu sous Wine, avec le message de l'échec. Les cadences
logicielles sous Wine sont proches du natif pour le décodage seul (la conversion RGBA y est plus
lente et très variable : 20 à 200 i/s).

## Ce qui marche

- **NVDEC (cuda) sous Linux** : H.264 et HEVC, 1080p et 4K, bien au-delà de 60 i/s (4K : ~150 à
  230 i/s avec transfert vers la mémoire système).
- Compilation croisée `x86_64-pc-windows-gnu` de ffmpeg-next contre le build win64 BtbN (DLL +
  bibliothèques d'import `.dll.a`), exécution de l'`.exe` sous Wine avec les DLL ffmpeg à côté.
- Repli automatique et signalé sur le logiciel (VAAPI absent ici, D3D11VA et CUDA sous Wine).
- Le décodage logiciel de ce banc d'essai est très rapide (contenu `testsrc2` simple et 32
  threads) : il surestime un PC de bureau modeste. Le 4K H.264 en logiciel tient 60 i/s ici ;
  ce ne sera pas le cas partout, ni avec plusieurs flux.

## Ce qui ne marche pas, et pourquoi

- **VAAPI sous Linux** : `av_hwdevice_ctx_create` échoue (« Input/output error », « Failed to
  initialise VAAPI connection »). Le pilote NVIDIA n'expose pas VA-API (il faudrait
  `nvidia-vaapi-driver`, sans intérêt face à NVDEC). VAAPI reste utile pour les GPU Intel / AMD,
  non testés ici.
- **D3D11VA sous Wine** : la création du périphérique D3D11VA échoue. Cause probable (non
  démontrée ici) : Wine n'implémente pas `ID3D11VideoDevice` / DXVA2 décodage avec un
  pilote GPU, ce que ffmpeg exige. Ce n'est donc pas une preuve contre D3D11VA sur Windows.
- **CUDA sous Wine** : `av_hwdevice_ctx_create` échoue avec « Operation not permitted ». Cause
  probable (non démontrée) : ffmpeg charge `nvcuda.dll` dynamiquement ; sous Wine il faut le
  `nvcuda.dll` de Wine relié à `libcuda.so.1` de l'hôte, qui n'est pas exposé dans ce préfixe
  (`~/.wine-projekt` créé à la volée, `wine32` absent). À investiguer seulement si on veut tester
  CUDA sous Wine ; le vrai PC Windows tranchera.
- **Lenteur de la conversion** : swscale NV12 vers RGBA est mono-thread (~100 à 200 i/s en 1080p,
  ~20 à 150 i/s en 4K) et deviendrait le goulot. Le transfert GPU vers mémoire est aussi pénalisé
  par l'allocation d'un nouveau tampon à chaque image. Ces deux coûts disparaissent avec le
  zéro-copie ou avec une conversion YUV vers RGB dans un shader wgpu (voir pistes).
- **Compilation croisée, deux contournements dans `video-probe.sh`** : les en-têtes mingw-w64
  n'ont pas `d3d12video.h`, et les intrinsèques AMX de clang produisent un type Rust invalide
  quand bindgen lit les en-têtes Windows. Le script crée des en-têtes vides (hors du dépôt) passés
  par `BINDGEN_EXTRA_CLANG_ARGS_x86_64_pc_windows_gnu`. Avec la cible msvc ce problème n'existe
  probablement pas (SDK Windows complet), mais la compilation depuis Linux y est plus lourde.

## Recommandation pour Projekt

1. **Ordre d'accélérateurs** : Windows : **D3D11VA** d'abord (fonctionne sur NVIDIA, AMD et
   Intel, sans dépendance à CUDA), **NVDEC** ensuite en option si on veut le chemin CUDA
   (zéro-copie vers Vulkan/CUDA), **logiciel** en dernier recours. Linux : **NVDEC** (NVIDIA),
   VAAPI (Intel / AMD), logiciel. C'est exactement l'ordre d'`HwBackend::Auto`. Le repli logiciel
   signalé est indispensable : il a servi pour VAAPI, D3D11VA et CUDA sous Wine dans cet essai.
2. **Cible** : ffmpeg-next se compile bien en `x86_64-pc-windows-gnu` depuis Linux, avec une
   exécution vérifiée sous Wine pour le logiciel. Garder **gnu** pour le développement et la CI
   Linux ; **msvc** reste préférable pour la distribution finale si wgpu / DX12 / pilotes posent
   problème, mais la liaison ffmpeg (`.lib`) y est identique : le build BtbN fournit les deux
   formes (`*.lib` et `*.dll.a`). Décision à confirmer par un test sur le vrai PC Windows.
3. **Livraison** : placer à côté de l'exécutable les DLL du build partagé : `avcodec-62`,
   `avformat-62`, `avutil-60`, `swscale-9`, `swresample-6` (la sonde ne lie que celles-ci, plus
   `avdevice-62` et `avfilter-11` copiées par le script par simplicité).
   Le dossier `bin/` complet pèse 193 Mo avec `ffmpeg.exe` et ses outils, les DLL seules bien moins.
4. **Licence** : le build BtbN testé est **GPL v3** (x264 / x265 activés), ce qui contraindrait la
   licence de Projekt (MIT) à la distribution. Pour livrer, utiliser le build **LGPL**
   (`ffmpeg-n8.1-latest-win64-lgpl-shared-8.1.zip`, même schéma) : le décodage matériel H.264 /
   HEVC passe par les APIs système (D3D11VA, NVDEC) et n'a pas besoin de x264 / x265, qui ne
   servent qu'à l'encodage. En LGPL, ffmpeg doit rester en DLL séparées (c'est le cas) et la
   notice de licence ainsi que le moyen de remplacer les DLL doivent être fournis. L'export MP4
   (encodage) existant utilise le binaire ffmpeg du système : à revoir séparément.
5. **Performance** : en 4K, ne pas passer par swscale RGBA. Sortir du NV12 et convertir dans un
   shader, ou viser le zéro-copie.

## Pistes zéro-copie vers wgpu (hors périmètre, non essayées)

- **D3D11 partagé (Windows)** : décoder en `AV_PIX_FMT_D3D11` dans un périphérique D3D11 créé
  par l'application, puis partager la texture NV12 avec le périphérique DX12 de wgpu via un
  handle partagé (`IDXGIResource1::CreateSharedHandle`, import `ID3D12Device::OpenSharedHandle`,
  puis `wgpu::hal::dx12` pour envelopper la ressource). Exige `wgpu-hal` et du code unsafe ; les
  textures de décodage sont des tableaux de textures (`texture_array`, index d'image à gérer).
- **CUDA vers Vulkan (NVIDIA, Linux et Windows)** : décoder en `AV_PIX_FMT_CUDA`, exporter la
  mémoire CUDA en objet externe (`cuMemExport...` / `VK_KHR_external_memory`), l'importer côté
  Vulkan via `wgpu::hal::vulkan`. Lié à NVIDIA seulement.
- **Vulkan Video (ffmpeg 8)** : `AV_HWDEVICE_TYPE_VULKAN` partagé avec l'instance Vulkan de wgpu
  (`AVVulkanDeviceContext` rempli depuis `wgpu::hal`), décodage directement dans des `VkImage`.
  Piste la plus propre sur le long terme (même pilote, sans interop), mais dépend de la maturité
  de Vulkan Video côté pilotes, surtout sous Windows.
- **Repli intermédiaire sans zéro-copie** : transfert en NV12, téléversement de deux textures
  (R8 pour Y, RG8 pour UV) avec `queue.write_texture` et conversion YUV vers RGB dans un shader.
  À 4K60 : environ 12 Mo par image, soit ~750 Mo/s de bande passante, acceptable pour un flux,
  tendu pour plusieurs.

## À tester sur le vrai PC Windows du collègue

1. Lancer `projekt-video-probe.exe` (build `win-probe`, DLL à côté) avec `--hw d3d11va`, `cuda`,
   `aucun` et `auto` sur les trois vidéos de `~/.cache/projekt/video-test/` : l'accélérateur
   réellement utilisé, les cadences, l'absence de repli inattendu.
2. Les GPU réellement présents : NVIDIA, AMD, Intel intégré, portable hybride (D3D11VA doit
   choisir le bon adaptateur ; ici `av_hwdevice_ctx_create` prend l'adaptateur par défaut).
3. Cible `msvc` contre `gnu` : mêmes résultats ? Taille et chargement des DLL, version du runtime.
4. Build **LGPL** à la place du GPL : D3D11VA et NVDEC fonctionnent-ils toujours (attendu : oui).
5. Codecs réels du projet : H.264 10 bits, HEVC 10 bits, ProRes / HAP / AV1 (D3D11VA AV1 selon le
   GPU), et des vidéos non synthétiques (le banc d'essai `testsrc2` est trop facile).
6. Plusieurs flux simultanés (2 à 4 vidéos 1080p60) : charge CPU / GPU, mémoire, limites de
   sessions NVDEC.
7. Tenue dans la durée (boucles, `seek`, fin de fichier) et coûts d'ouverture (~350 ms avec NVDEC
   ici contre ~10 ms en logiciel).
8. Pilote GPU ancien ou absent : le repli logiciel s'active-t-il proprement, sans plantage ?
9. Machine sans DLL VC++ / antivirus : démarrage de l'`.exe` avec les DLL ffmpeg livrées.
10. Mesure du transfert GPU vers mémoire avec tampons réutilisés (et mémoire épinglée), pour
    chiffrer le coût réel avant d'investir dans le zéro-copie.

## Intégration dans Projekt (nœud `texture.video`)

Le nœud Vidéo applique les conclusions ci-dessus :

- **Fil dédié** : `projekt_video::Lecteur` ouvre et décode dans son propre fil, avec une file
  d'images bornée (6 images). Le fil de rendu ne décode jamais : il choisit l'image à
  afficher (`avancer_vers`) et la téléverse.
- **Accélérateur** : `HwBackend::Auto` (Linux : NVDEC puis VAAPI puis logiciel ; Windows :
  D3D11VA puis NVDEC puis logiciel). Le paramètre « Accélérateur » du nœud permet de forcer
  l'un d'eux. L'accélérateur réellement utilisé, la résolution et la cadence affichée sont
  écrits sur le nœud (et dans le panneau Paramètres).
- **NV12 en shader** : sortie NV12 du décodeur, deux textures (Y en R8, UV en RG8), conversion
  en RGB dans un shader (BT.709, plage limitée ou pleine selon le flux). Aucun swscale RGBA.
  Un flux logiciel 8 bits 4:2:0 est réarrangé en NV12 côté CPU (sans conversion de couleur) ;
  les autres formats non NV12 passent par un swscale YUV vers NV12 (pas de RGB).
- **Mode de temps** : *Libre* (horloge du nœud, lecture / pause, vitesse, boucle) ou *Calé sur
  l'horloge du projet* : la position vidéo vaut `temps * vitesse + décalage` (modulo la durée
  en boucle). Hors ligne (export), le moteur attend l'image voulue (10 s au plus) : même temps,
  même image, quel que soit l'historique (lecture séquentielle ou saut en arrière / en avant),
  c'est ce qui rend l'export déterministe. En direct, le rendu n'attend jamais : pendant une
  ouverture, un saut ou un retard du décodeur, l'image précédente reste, et le nœud se déclare
  en attente tant que l'image voulue n'est pas affichée (une capture réévalue jusque-là).
  L'image voulue est celle dont l'horodatage est le plus grand parmi ceux inférieurs ou égaux à
  la position. Troisième mode, *Transport d'Ableton*, voir ci-dessous.
- **Cargo** : la feature `video` de `projekt-app` (activée par défaut) lie ffmpeg. Sous Linux,
  ce sont les en-têtes et bibliothèques du système (testé avec FFmpeg 6.1 : `ffmpeg-next` 9.1
  compile contre 6.1 comme contre 8.1). `cargo build --no-default-features -p projekt-app`
  compile sans ffmpeg : le nœud existe alors mais signale que la vidéo n'est pas compilée.
- **Windows** : `bash scripts/build-windows.sh` télécharge le build partagé **LGPL**
  (`scripts/ffmpeg-dev.sh win`), compile avec la feature `video` et copie les DLL ffmpeg
  (`avcodec-62`, `avformat-62`, `avutil-60`, `swscale-9`, `swresample-6`, `avdevice-62`,
  `avfilter-11`) et la licence dans `dist/windows/Projekt/`. Le script échoue si le build
  utilisé n'est pas le LGPL ou si une DLL importée manque. L'empreinte du build livré est
  épinglée dans `scripts/ffmpeg-versions.env`. Reste à faire : tester sur un vrai PC Windows
  (voir plus haut).

### Lecture à rebours et cache d'images

`speed` va de -8 à 8. Le lecteur détecte aussi les positions qui descendent avec une vitesse
positive (rembobinage par des clés sur `offset`).

**Cache** (`projekt_video::FrameCache`) : les images reçues du décodeur restent en **mémoire
vive**, en YUV, dans un cache LRU borné par `cache_mb` (256 Mo par défaut, 0 pour le couper,
jamais plus de la moitié de la mémoire disponible au moment du réglage, lue sous Linux). Aucune
n'est en mémoire GPU : `Operator::gpu_bytes` ne change pas. Chaque entrée retient l'horodatage
de l'image suivante du fichier : le cache ne répond à une position que s'il est sûr qu'aucune
image ne manque entre les deux. Un aller-retour court ne redécode rien et ne demande aucun
saut ; une boucle courte tient entière dans le cache.

**Rebours** : quand la position descend et que le cache n'a pas l'image, le fil de décodage
travaille par blocs. Il saute à l'image clé précédente, décode vers l'avant jusqu'à la limite
du bloc en ne gardant que les dernières images, puis les livre de la dernière à la première. Le
bloc suivant se prépare pendant que le courant est affiché. En boucle, le début du fichier
enchaîne sur la fin.

- Taille d'un bloc : la moitié de `max(cache_mb, 128 Mo)`, de 4 à 120 images. Les deux blocs
  (affiché et préparé) s'ajoutent au cache : en rebours, le nœud peut donc occuper jusqu'à
  environ deux fois `cache_mb`.
- Coût : un saut décodeur par bloc, jamais un par image. Quand l'écart entre images clés
  dépasse la taille d'un bloc, le début du groupe d'images est redécodé à chaque bloc (sans
  transfert ni conversion). Pour une vidéo faite pour être rembobinée, une image clé par
  seconde (`-g 30`) est le plus confortable.
- Un recul de plus d'une seconde d'un coup, hors lecture à rebours, reste un simple saut.
- Les vecteurs de mouvement restent ceux du sens du fichier : ils ne sont pas inversés.

Mesure (RTX 4070 Laptop, `--release`, `testsrc2` H.264 2560x1080 30 i/s, image clé toutes les
250 images, mode non bloquant, 12 s à vitesse -1 en temps réel) : aucune image en retard sur
360, avec NVDEC comme en logiciel, 15 sauts décodeur en tout. `testsrc2` se décode facilement :
une vraie vidéo coûtera plus.

Tests : `crates/projekt-video/tests/reverse.rs` (images à l'envers identiques à la lecture
normale, nombre de sauts, boucle à rebours, aller-retour sans redécodage, positions en
désordre) et `texture_video.rs` (vitesse -1 sur le nœud).

### Mode de temps « Transport d'Ableton »

Position = `temps du transport * vitesse + décalage` (modulo la durée en boucle). Le temps du
transport est la position de Live en noires, convertie en secondes au **tempo courant** (les
changements de tempo passés ne sont pas intégrés). `offset_unit` choisit l'unité du décalage :
secondes, ou mesures (`numérateur * 4 / dénominateur` noires au tempo courant).

- Transport arrêté : le temps du transport est gelé à sa dernière valeur en lecture, l'image
  ne bouge plus (`vitesse` et `décalage` restent modifiables). Si le nœud n'a jamais vu le
  transport jouer, il suit la position annoncée par Live.
- Sans Ableton : temps du transport nul (ou le dernier connu si la liaison se coupe).
- En direct, le rendu n'attend pas l'image (comme en mode libre). Hors ligne (export, avec le
  transport simulé de `--position`), il l'attend : deux exports donnent les mêmes images.

Test sur une horloge simulée : `transport_mode_follows_a_simulated_ableton_clock`.

### Cadences mesurées du nœud (RTX 4070 Laptop, Linux, NVDEC)

Mesure : test `mesure_de_cadence` (`projekt-engine`, `--release`, nœud en mode calé, sortie
RGBA 16 bits flottant 1920x1080, 300 images consécutives après l'ouverture, attente de la
fin des commandes GPU comprise, pas de relecture vers le CPU). Chaque ligne couvre tout le
chemin : décodage dans le fil, transfert GPU vers mémoire, téléversement NV12, passe de
conversion. Une seule mesure par cellule, machine partagée : seul l'ordre de grandeur compte.

| Vidéo | NVDEC (Auto) | Logiciel | Ouverture NVDEC / logiciel |
| --- | ---: | ---: | ---: |
| H.264 1080p 60 i/s | 666 i/s | 1167 i/s | 174 ms / 55 ms |
| HEVC 1080p 60 i/s | 1040 i/s | 797 i/s | 109 ms / 34 ms |
| H.264 4K 60 i/s | **153 i/s** | 257 i/s | 240 ms / 127 ms |

Dans tous les cas la cadence dépasse largement 60 i/s, 4K comprise, sans swscale RGBA (la
conversion RGBA mesurée à l'étape 0 plafonnait à 17 à 110 i/s). Comme à l'étape 0, le
logiciel est plus rapide que NVDEC sur ce banc (contenu `testsrc2` très simple, 32 threads) :
NVDEC reste le bon choix pour libérer le CPU et pour des contenus réels lourds. À 4K, le
transfert GPU vers mémoire puis le téléversement (environ 12 Mo par image) deviennent le
facteur limitant : le zéro-copie (pistes ci-dessus) reste l'étape suivante pour plusieurs flux.

Reproduire :

```sh
PROJEKT_VIDEO_MEASURE=fichier1080.mp4,fichier4k.mp4 cargo test -p projekt-engine \
  --features video --release mesure_de_cadence -- --ignored --nocapture
```

### Logiciel 8 bits 4:2:0 en 4K : chemin natif (sans swscale)

Vidéo `h264-4k60.mp4` (H.264 3840x2160, YUV420P 8 bits, 60 i/s), sonde `projekt-video-probe
--hw aucun --sortie nv12 --images 300`, `--release`, même machine. Avant ce changement, la même
sortie NV12 passait par swscale : 97 i/s en conversion (mesure de l'essai précédent, même banc).

| Étape | Après le changement (deux passages) |
| --- | ---: |
| décodage seul | 291 et 315 i/s |
| décodage + transfert (logiciel : sans effet) | 339 et 315 i/s |
| décodage + réarrangement NV12 | 107 et 142 i/s |

Le réarrangement NV12 ne coûte qu'un passage mémoire sur la chroma (environ 12 Mo par image en
4K, sans conversion de couleur) : la cadence reste bien au-dessus de 60 i/s. Le test unitaire
`yuv420_8_bits_4k_se_reconstitue_en_nv12_sans_changer_les_valeurs` (`projekt-video`, feature
`ffmpeg`) vérifie, sur une image 4K synthétique, que le plan Y et les plans U et V sont
recopiés à l'identique.

Mesure du nœud complet (téléversement et shader compris) : non relancée dans cette passe. La
commande `mesure_de_cadence` (ci-dessus) s'est arrêtée en erreur de segmentation dans le
binaire de test : `ldd` montre `libavcodec.so.60` (FFmpeg système) au lieu du build 8.1 du
script `ffmpeg-dev.sh`, alors que le binaire de la sonde, lié dans le même environnement, charge
le bon build. Cause non identifiée (liaison du binaire de test, pas le décodeur : la sonde
décode la même vidéo sans erreur) ; à relancer après correction de la liaison.

## Vidéo UHD du Soleil (NASA SDO / SVS) : formats 10 bits, ProRes, mouvement

Cible : lire sans à-coups les vidéos UHD du Soleil de la NASA (souvent H.264 4K 8 bits, HEVC 4K
10 bits, ou ProRes 422 4K en `.mov`). Pour les essais, le projet de test `tests/fixtures/soleil.projekt` attend la vidéo dans
`tests/fixtures/media/soleil.mp4` (dossier `media/` ignoré par git).

### Formats pris en charge

| Source | Décodage | Ce que reçoit le nœud | Conversion en RGB |
| --- | --- | --- | --- |
| H.264 / HEVC 8 bits 4:2:0 | matériel (NVDEC, D3D11VA, VAAPI) ou logiciel | NV12 | shader ; en logiciel, NV12 reconstitué sans swscale |
| HEVC Main 10 (`yuv420p10`, matériel : P010) | matériel ou logiciel | `Yuv16` (échantillons 16 bits) | shader, sans swscale |
| ProRes 422 (`yuv422p10`), 4444 (`yuv444p12`), H.264 4:2:2 / 4:4:4 | logiciel multithread (images et tranches) | `Yuv16` | shader, sans swscale |
| tout le reste (RGB, formats rares) | repli swscale vers NV12 | NV12 | shader |

Toute demande de rendu GPU passe par ce chemin natif : `DecoderOptions::default()` demande
`Nv12` avec `natif`. `Rgba` (swscale, conversion CPU) n'est réservé qu'aux usages CPU explicites
(la sonde `--sortie rgba`, les tests), et le nœud vidéo le refuse.

`Yuv16` : plan Y puis plan UV **entrelacé**, échantillons de 16 bits petit-boutiens. Les
échantillons planaires (`yuv420p10`, `yuv422p10`, `yuv444p12`, 8 bits non 4:2:0...) sont
simplement entrelacés côté CPU (pas de swscale) ; le P010 du décodage matériel est copié tel
quel (valeurs alignées à gauche, `unite` 65536). Côté GPU, les 16 bits sont téléversés en
octets (Y en RG8, UV en RGBA8) et reconstitués dans le shader, avec un filtrage bilinéaire fait
à la main : aucun format 16 bits normalisé n'est nécessaire, donc aucune extension wgpu. La
matrice (BT.601, BT.709 par défaut, BT.2020) et la plage (limitée ou pleine) viennent des
étiquettes du flux.

Le **décodage matériel 10 bits** (HEVC Main 10 via NVDEC ou D3D11VA) rend du P010 ; vérifié ici
avec NVDEC. Les profils que l'accélérateur ne sait pas faire (ProRes, 4:2:2) retombent sur le
logiciel, signalé dans les notes du nœud (« repli sur le décodage logiciel »).

### Rotation, proportions, boucle, démarrage

- **Rotation** : la matrice d'affichage du conteneur (0 / 90 / 180 / 270 degrés) est lue à
  l'ouverture et appliquée dans le shader ; la taille affichée (donc l'ajustement
  Remplir / Tout montrer) en tient compte. **Proportions** : le rapport d'aspect des pixels
  (`sample_aspect_ratio`) élargit l'image affichée.
- **Boucle sans saccade** : en boucle, le fil de décodage repart seul au début dès la fin du
  fichier, pendant que la file contient encore les dernières images ; les images du tour
  suivant ne sont montrées que quand la position a fait le tour. Plus de `seek` au moment du
  retour (le test `la_boucle_ne_demande_aucun_saut` compte les sauts : zéro).
- **Démarrage rapide, lecture décalée** : un décalage de départ au-delà de 0,5 s saute
  directement à l'image clé voulue, sans décoder depuis le début, même avant la fin de
  l'ouverture. L'ouverture se fait dans le fil de décodage (le rendu n'attend pas).
- Changer l'accélérateur ou l'option « vecteurs de mouvement » du nœud rouvre le fichier mais
  garde la position de lecture.

### Vecteurs de mouvement (datamoshing)

Paramètre **« Vecteurs de mouvement »** du nœud Vidéo (désactivé par défaut) : le décodeur
exporte les vecteurs de mouvement du flux (`flags2 +export_mvs`, données latérales
`AV_FRAME_DATA_MOTION_VECTORS`) et le nœud rend une seconde sortie Texture, **« mouvement »**.

- **Décodage logiciel seulement** : l'option force le logiciel (les accélérateurs matériels
  n'exportent pas les vecteurs) ; la note « NVDEC ignoré : les vecteurs de mouvement exigent le
  décodage logiciel » s'affiche sur le nœud si un accélérateur était demandé.
- **Format** : RG16Float, (dx, dy) en **pixels de la vidéo**, positif vers la droite et vers le
  bas : déplacement du contenu depuis son image de référence vers l'image courante. La texture
  est une grille de cellules de 8 x 8 pixels (3840x2160 donne 480x270) : chaque bloc de
  prédiction remplit les cellules qu'il recouvre, une cellule intra ou non couverte vaut zéro.
  La grille couvre toute l'image : l'échantillonner avec les coordonnées uv de l'image donne le
  mouvement du pixel sous-jacent (filtrage linéaire : les bords de blocs sont adoucis).
- **Sortie sans option** : le port « mouvement » n'a alors pas de texture (un nœud relié reçoit
  une entrée vide, pas l'image).
- Les images sans vecteurs (image intra, début de GOP) donnent un champ nul. Les flux sans
  prédiction temporelle (ProRes, intra seul) n'en produisent jamais.
- Plomberie : un opérateur peut exposer des sorties Texture secondaires
  (`Operateur::textures_secondaires`) ; le moteur route la texture selon le port de départ du
  lien (`Graph::entrees_effectives_ports`).

### Tests (vidéos générées par ffmpeg, jamais versionnées)

Générées dans un dossier temporaire par `ffmpeg` (testsrc2 3840x2160 : H.264, HEVC `main10`
via libx265, ProRes via `prores_ks`), supprimées en fin de test ; les tests sont sautés si
ffmpeg ou l'encodeur manque.

- `crates/projekt-video/tests/formats.rs` : HEVC 4K 10 bits et ProRes 422 4K décodés en
  logiciel **identiques bit à bit** aux échantillons de `ffmpeg -f rawvideo`, HEVC avec
  accélération matérielle (P010, à l'arrondi près), ProRes 4444, H.264 4:2:2 8 bits,
  vecteurs de mouvement d'un défilement de 10 px/image (déplacement moyen positif), rotation
  et proportions du conteneur, boucle sans seek, départ décalé aux cadences 24 / 25 / 30 / 60.
- `texture_video.rs` (moteur) : le nœud convertit HEVC 10 bits, ProRes et H.264 en 4K en RGB, comparé
  à la conversion de ffmpeg (écart moyen par blocs de 30 px : 0,01 à 0,03 sur 255, avec et sans
  accélérateur), rotations 90 / 180 / 270 comparées à la rotation automatique de ffmpeg, sortie
  « mouvement » (RG16Float 40x23 pour du 320x180, relayée à un nœud aval), boucle du nœud.

### Cadences UHD mesurées

Machine : RTX 4070 Laptop (pilote 595.99), 32 threads CPU, Linux, FFmpeg système 6.1.
Test `mesure_uhd` (`--release`) : vidéos 4K `testsrc2` (2 s, ProRes 1 s) à 24 / 25 / 30 / 60
i/s, nœud en mode calé et **en boucle** sur une sortie RGBA 16 bits flottant 1920x1080, 240
images consécutives où chaque évaluation avance d'une image de la vidéo (la valeur est donc la
cadence maximale que le nœud tient, boucle comprise), attente de fin des commandes GPU
comprise. « Ouverture » : durée de la première évaluation (fichier ouvert et première image
prête). Une mesure par ligne, machine partagée avec d'autres tâches : seul l'ordre de grandeur
compte.

| Vidéo 4K | Accélérateur | Cadence tenue | Ouverture |
| --- | --- | ---: | ---: |
| H.264 8 bits 24 i/s | NVDEC (auto) | 72 i/s | 290 ms |
| H.264 8 bits 24 i/s | logiciel | 152 i/s | 172 ms |
| H.264 8 bits 25 i/s | NVDEC (auto) | 94 i/s | 180 ms |
| H.264 8 bits 25 i/s | logiciel | 231 i/s | 91 ms |
| H.264 8 bits 30 i/s | NVDEC (auto) | 95 i/s | 181 ms |
| H.264 8 bits 30 i/s | logiciel | 224 i/s | 89 ms |
| H.264 8 bits 60 i/s | NVDEC (auto) | 97 i/s | 168 ms |
| H.264 8 bits 60 i/s | logiciel | 259 i/s | 94 ms |
| HEVC Main 10 24 i/s | NVDEC (auto, P010) | 143 i/s | 160 ms |
| HEVC Main 10 24 i/s | logiciel | 121 i/s | 157 ms |
| HEVC Main 10 25 i/s | NVDEC (auto, P010) | 105 i/s | 183 ms |
| HEVC Main 10 25 i/s | logiciel | 117 i/s | 141 ms |
| HEVC Main 10 30 i/s | NVDEC (auto, P010) | 106 i/s | 187 ms |
| HEVC Main 10 30 i/s | logiciel | 134 i/s | 151 ms |
| HEVC Main 10 60 i/s | NVDEC (auto, P010) | 117 i/s | 198 ms |
| HEVC Main 10 60 i/s | logiciel | 93 i/s | 312 ms |
| ProRes 422 24 i/s | logiciel (auto : repli) | 50 i/s | 405 ms (auto) / 165 ms |
| ProRes 422 25 i/s | logiciel (auto : repli) | 57 i/s | 210 ms (auto) / 139 ms |
| ProRes 422 30 i/s | logiciel (auto : repli) | 57 i/s | 218 ms (auto) / 126 ms |
| ProRes 422 60 i/s | logiciel (auto : repli) | 62 i/s | 221 ms (auto) / 125 ms |

(ProRes : « auto » et « logiciel » ont donné la même chose à 50 à 67 i/s près, aucun
accélérateur ne prend ProRes ; la cadence tenue ci-dessus est celle d'« auto », le logiciel
forcé a donné 51 / 59 / 58 / 67 i/s.)

Lecture :

- **24, 25, 30 et 60 i/s en H.264 et HEVC 10 bits** : la cadence tenue (93 à 259 i/s) dépasse
  largement la cadence de la vidéo, 60 i/s compris, en matériel comme en logiciel.
- **ProRes 422 4K** : 50 à 67 i/s, soit juste de quoi lire du 24 / 25 / 30 i/s avec de la marge
  (près de deux fois) et du 60 i/s sans marge ; le décodage ProRes (logiciel, 32 threads) et le
  téléversement de 25 Mo par image (Y 16 bits + UV 4:2:2 16 bits) sont les facteurs limitants.
  Sur un PC de bureau moins doté en coeurs, prévoir du ProRes 4K 60 i/s en dessous de 60.
- Le matériel (NVDEC) tient mieux que le logiciel sur les contenus durs (HEVC 4K 60), moins
  bien sur ce banc `testsrc2` très simple (voir plus haut) : à confirmer avec une vraie vidéo
  du Soleil.
- Ouverture : 90 à 400 ms (NVDEC ou ProRes, jusqu'à 410 ms), le premier rendu n'attend pas
  plus : l'ouverture se fait dans le fil de décodage en mode libre.

Reproduire :

```sh
PROJEKT_VIDEO_UHD=/tmp/uhd.md cargo test -p projekt-engine --features video --release \
  mesure_uhd -- --ignored --nocapture
cargo test -p projekt-video --features ffmpeg --release --test formats
cargo test -p projekt-engine --features video --release texture_video
```
