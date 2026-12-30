# Fluide 2D (`texture.fluid`)

Fluide incompressible sur le GPU, en passes compute. Code : `operators/texture_fluid.rs`,
définition : `nodes/texture_fluid.rs`.

## Ports

| Port | Rôle |
|---|---|
| `emission` (facultative) | couleur injectée, au débit `injection` × luminance (alpha compris) ; la luminance chauffe aussi le fluide |
| `velocity` (facultative) | champ de vitesse qui entraîne le fluide, au format `velocity_encoding` |
| `obstacles` (facultative) | masque : luminance × alpha > 0,5 = solide |
| `output` | couleur (encre), à la résolution de sortie, alpha 1 sur fond noir |
| `velocity` | champ de vitesse à la résolution de simulation, RGBA 16 bits flottant, format `output_encoding` |

Sans `emission`, trois jets colorés tournent autour du centre : le nœud n'est jamais noir.

## Calcul

Grille de `W x H` cellules carrées (sortie × `scale`, 2048 de côté au plus). La vitesse est
décalée (grille MAC) : composante horizontale sur la face gauche, verticale sur la face haute,
ce qui rend la projection exacte à la limite et fait des murs, obstacles et bords ouverts une
simple question de faces bloquées. Vitesses internes en hauteurs d'image par seconde, bornées à 8.

Un pas : advection de la vitesse (avec injection, champ reçu, flottabilité, gravité, dissipation),
viscosité, confinement de tourbillon, divergence, pression (Jacobi amorti à 0,8, `iterations` de 1
à 80, amorcé par la pression précédente), projection, advection de la couleur.

- **Jacobi amorti** : le Jacobi simple n'amortit jamais le mode en damier de la grille ; le champ
  dépendait alors de la parité du nombre d'itérations.
- **Cadence** : le temps écoulé est découpé en pas fixes de 1/60 s, 4 au plus par image. L'état ne
  dépend que du nombre de pas, identique à 30, 60 ou 144 i/s. Sous 15 i/s, la simulation ralentit.
  À plus de 60 i/s, certaines images ne font aucun pas : la simulation avance à 60 Hz.
- **Flottabilité et gravité** : la flottabilité soulève la chaleur (injectée avec l'émission, qui
  refroidit en 1 s environ) ; la gravité pèse sur l'encre (valeur positive vers le bas).
- **Bords** : fermés (murs), ouverts (pression nulle dehors, aucune encre n'entre) ou en boucle.
- **Obstacles** : faces bloquées, encre nulle, et remontée des trajectoires par petits segments
  arrêtés avant un solide (rien ne saute par-dessus une paroi).
- **Stabilité** : advection semi-lagrangienne, mélanges convexes, valeurs non finies remplacées
  par 0 en entrée et à chaque pas.
- **Remise à zéro** : tant que `reset` est vrai, la simulation reste vide. Changer la taille de la
  grille (`scale` ou résolution de sortie) la redémarre aussi.

## Formats du champ de vitesse

`v` en hauteurs d'image par seconde (x vers la droite, y vers le bas), `uv` la même vitesse en
coordonnées normalisées par seconde (`uv.x = v.x × H / W`), `(w, h)` la taille de la texture du
champ. Les mêmes quatre formats servent à l'entrée et à la sortie.

| Valeur | Format | `rg` | Pour |
|---|---|---|---|
| 0 (défaut) | carte RG de Déplacement | `0,5 + v / 120` | `texture.displace`, mode « canaux RG » ; sortie par défaut de `texture.optical_flow` |
| 1 | mouvement de Datamosh | `uv × 8 × (w, h) / 60` | entrée `motion` de `texture.datamosh` |
| 2 | uv par image à 60 i/s | `uv / 60` | format « uv » de `texture.optical_flow` |
| 3 | uv par seconde | `uv` | entrée `field` de `texture.particles` |

- **Depuis le flux optique** : choisir le même format des deux côtés, et l'échelle des vecteurs
  « Par image à 60 i/s » (`rate` = 1). Avec `rate` = 0, une source à 30 i/s serait vue deux fois
  trop rapide.
- **Vers Déplacement** : le décalage vaut le mouvement d'une image à 60 i/s, donc faible.
  Monter `velocity_scale` pour un effet visible.
- **Vers Particules** : format 3 et `field_offset` à 0. Les particules lisent le champ comme une
  accélération, réglée par `force_field`.
- **Vers Datamosh** : format 1.
- En RGBA 8 bits (hors sortie de ce nœud, toujours en 16 bits), seul le format 0 garde le signe.

**Limite connue du moteur** : un relais (`output.screen`) relié à une sortie secondaire montre la
sortie principale du nœud source. Pour voir le champ à l'écran, le faire passer par un nœud image
(`texture.shader`, `texture.levels`...), qui lit bien le port choisi.

## Coût mesuré

`cargo test -p projekt-engine --lib texture_fluid::tests::cost_in -- --ignored --nocapture`, sortie
1920 x 1080, un pas par image (60 i/s), NVIDIA GeForce RTX 4070 Laptop (Vulkan) :

| Simulation | Itérations | GPU par image |
|---|---|---|
| 1/4 (480 x 270) | 30 | 1,3 ms |
| 1/2 (960 x 540), défaut | 30 | 3,5 ms |
| 1/2 | 80 | 8 ms |
| pleine (1920 x 1080) | 30 | 12,5 ms |

À 30 i/s, chaque image fait deux pas, soit environ le double. Budget vérifié par le test : 8 ms à
demi-résolution (sauté sur adaptateur logiciel).

## Mesures des tests

- divergence (moyenne quadratique, 80 itérations) : divisée par plus de 4 (mesuré : 0,0025 avant
  projection, 0,0001 après) ;
- couleur sans dissipation, 2 s après la fin de l'émission : environ 90 % conservés ;
- mêmes images à 30, 60 et 144 i/s (2 niveaux sur 255 au plus).
