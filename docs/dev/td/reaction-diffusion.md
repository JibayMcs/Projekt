# Réaction-diffusion (`texture.reaction_diffusion`)

Modèle de Gray-Scott sur le GPU, en passes compute. Code : `operators/texture_reaction_diffusion.rs`,
définition : `nodes/texture_reaction_diffusion.rs`.

## Ports

| Port | Rôle |
|---|---|
| `seed` (facultative) | injecte le réactif B selon la luminance (alpha compris) |
| `modulation` (facultative) | rouge : feed, vert : kill ; 0,5 ne change rien, 0 et 1 valent moins et plus `feed_modulation` / `kill_modulation` |
| `output` | deux couleurs, ou sortie brute (A dans R, B dans G) pour `texture.color_map` |

Une image en niveaux de gris sur `modulation` fait varier feed et kill ensemble ; une image en
couleur les sépare.

## Réglages

- **Préréglage** : remplace `feed` et `kill`, qui ne servent qu'avec « Personnalisé ». En changer
  garde l'état : le motif se transforme en direct.
- **Diffusion A et B** : 1 et 0,5 par défaut, bornées à 1,2 (au-delà, le schéma explicite diverge).
- **Vitesse** : 0 à 4 fois 600 pas par seconde.
- **Échelle de simulation** : grille en fraction de la sortie (2048 cellules de côté au plus). Les
  motifs ont une taille fixe en cellules : une grille plus petite les grossit.
- **Bords** : en boucle ou fermés (aucun flux).
- **Graine** : position et contenu des germes de départ ; la changer redémarre la simulation.
- **Remise à zéro** : tant que `reset` est vrai, l'état de départ est maintenu.

| Préréglage | feed | kill | Aspect |
|---|---|---|---|
| Corail (défaut) | 0,0545 | 0,062 | traits épais qui poussent puis remplissent l'image |
| Taches | 0,030 | 0,062 | pastilles rangées |
| Labyrinthe | 0,029 | 0,057 | traits fins et ramifiés |
| Vagues | 0,018 | 0,047 | fronts en mouvement permanent |
| Division | 0,0367 | 0,0649 | cellules qui se dédoublent |

La valeur « vagues » souvent citée (0,014 / 0,045) s'éteint avec ce laplacien et ce pas de temps,
d'où 0,018 / 0,047.

## Calcul

- État (A, B) en flottants 32 bits dans deux tampons de stockage alternés (`GpuState`). Des
  textures 16 bits perdraient les petits incréments du modèle.
- Un pas (dt = 1) : laplacien à 9 points (0,2 sur les côtés, 0,05 en diagonale), réaction, puis A
  et B bornés à [0, 1]. Les entrées non finies valent 0.
- Avec `seed` reliée, chaque pas ajoute `0,05 × luminance × (1 - B)`.
- **Départ** : 40 germes aléatoires et bruités. Avec `seed` reliée, seule l'image sème (une source
  noire laisse donc l'image unie). Débrancher `seed` ajoute les germes à l'état courant. Un motif
  éteint par des réglages extrêmes repart avec la remise à zéro.
- **Cadence** : le temps écoulé est converti en pas (600 × vitesse par seconde), 80 au plus par
  image (vitesse 4 à 30 i/s). L'excédent est abandonné : la simulation ralentit sans s'emballer.
  La première image montre l'état de départ.
- **Hors ligne** : l'état ne dépend que des réglages, des entrées et du nombre de pas. Le nœud est
  marqué à état (`.stateful()`), donc préchauffé par `--snapshot` et `--export`.
- Changer la taille de la grille (échelle ou résolution de sortie) redémarre la simulation.

## Coût mesuré

`cargo test -p projekt-engine --lib texture_reaction_diffusion::tests::cost_in -- --nocapture`,
sortie 1920 x 1080 à 60 i/s, NVIDIA GeForce RTX 4070 Laptop (Vulkan) :

| Simulation | Vitesse (pas par image) | GPU par image |
|---|---|---|
| 1/2 (960 x 540), défaut | 1 (10) | 0,9 ms |
| 1/2 | 4 (40) | 2,6 ms |
| pleine (1920 x 1080) | 1 (10) | 3,4 ms |

Budget vérifié par le test : 8 ms à demi-résolution (sauté sur adaptateur logiciel).
