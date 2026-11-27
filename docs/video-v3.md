# Décodage vidéo matériel de Projekt v3 : essai

Essai technique du risque principal de la v3 : décoder de la vidéo 1080p / 4K à 60 i/s avec
l'accélération matérielle, sous Linux et sous Windows (compilation croisée depuis Linux).

## Ce qui a été construit

| Élément | Rôle |
| --- | --- |
| `scripts/ffmpeg-dev.sh linux\|win` | Télécharge le build partagé BtbN (`ffmpeg-n8.1-latest-<plateforme>-gpl-shared-8.1`) dans `~/.cache/projekt/ffmpeg-dev/<linux\|win>/build`, idempotent, affiche `FFMPEG_DIR`, `PKG_CONFIG_PATH`, `LD_LIBRARY_PATH`. |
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

`scripts/ffmpeg-dev.sh` télécharge l'archive du tag `latest` de BtbN, un tag mutable : le contenu
change sans changer de nom de tag. Sans précaution, un binaire différent peut être utilisé sans
que personne ne le remarque. Le script calcule donc le SHA-256 de l'archive et l'affiche. Pour
épingler un build précis, il suffit de définir `PROJEKT_FFMPEG_SHA256` : le script refuse alors
toute archive dont l'empreinte diffère, y compris une archive déjà présente dans le cache.
Le téléchargement lui-même n'est pas signé, et l'empreinte n'a de valeur que si elle a été
relevée sur une archive de confiance. Avant toute livraison, il faut épingler l'empreinte de la
version retenue, ou accepter explicitement ce risque.

```sh
PROJEKT_FFMPEG_SHA256=<empreinte> eval "$(bash scripts/ffmpeg-dev.sh linux)"
```

### Chaîne de décodage

`av_hwdevice_ctx_create` (CUDA, D3D11VA ou VAAPI) -> contexte codec avec `hw_device_ctx` et un
callback `get_format` qui n'accepte que le format matériel voulu -> décodage de la première image
pour valider l'accélérateur -> `av_hwframe_transfer_data` (GPU vers mémoire, NV12) -> swscale vers
RGBA, ou NV12 compact. Si la création du périphérique, le support du codec, `get_format` ou le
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
