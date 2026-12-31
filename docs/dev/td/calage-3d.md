# Calage 3D d'un projecteur

Retrouver la position et l'optique d'un projecteur à partir de paires « point du modèle 3D,
position sur l'image projetée », pour qu'un Rendu 3D du bâtiment tombe sur la façade.

## Morceaux

| Où | Rôle |
|---|---|
| `projekt-graph/src/projector_solve.rs` | solveur pur (`solve`), projection de référence (`project`), lecture et écriture des paires |
| `channels.projector_align` | nœud « Projecteur calé » : paires, valeurs connues, canaux de caméra |
| `projekt-graph/src/camera.rs` | `shift_x`, `shift_y`, canal `EXACT_CAMERA_CHANNEL` |
| `projekt-engine/src/render3d.rs` | `Camera::shift`, `Camera::orbit_exact` |
| `projekt-app/src/projector_align.rs` et son dossier | fenêtre du modèle, choix d'un sommet, état du calage |
| `projekt-app/src/mapping/crosses.rs` | croix et fil de fer sur la sortie, dans le mode mapping |

## Paires

Paramètre texte `pairs`, en JSON :

```json
[{"x": -6, "y": 0, "z": 0, "u": 0.21, "v": 0.83}, ...]
```

`x`, `y`, `z` : le point dans l'espace de la scène du Rendu 3D, Y vers le haut, donc après les
nœuds Transformation du modèle. `u`, `v` : sa position sur l'image, de (0, 0) en haut à gauche à
(1, 1) en bas à droite. Les erreurs sont en pixels de `width` x `height`. Seul le rapport de ces
deux valeurs joue sur le résultat : il doit être celui de la sortie du Rendu 3D. 256 paires au plus.

## Décalage d'optique

`shift_x` et `shift_y` sont en tailles d'image, dans le sens des fiches de projecteurs : l'image
glisse vers la droite et vers le haut. Avec `shift_y = 0,5`, l'axe de l'optique tombe sur le bord
bas de l'image. En NDC : `x = f X / Z / aspect - 2 shift_x`, `y = f Y / Z - 2 shift_y`.

Présents sur Caméra 3D, Rendu 3D, Relief 3D et Lidar (paramètres, canaux, trajectoires et points de
vue) et dans la fenêtre de cadrage. Le décalage passe par la matrice de projection (maillages,
points, particules, découpe), plus trois endroits qui n'utilisent pas cette matrice :

- splats : centre, rejet hors champ et borne du jacobien, tous recentrés sur l'image visible ;
- fond d'environnement : la direction du milieu de l'image n'est plus l'axe ;
- SSAO : son entrée `camera` (la même caméra que le Rendu 3D) donne `fov`, `shift_x` et `shift_y`,
  lus comme le Rendu 3D les lit. Sans entrée, ce sont ses paramètres, à recopier du Rendu 3D.
  `near` et `far` restent des réglages.

Les projections panoramiques l'ignorent, comme le champ de vision. À 0, la matrice est la même au
bit près. Les images d'une scène de contrôle (maillages, points, splats, environnement, brouillard,
MSAA, SSAO, relief, lidar) ont été comparées octet par octet à celles d'avant : aucune différence.

## Calcul

Inconnues : position (3), orientation (3), focale (1), décalage (2).

1. Points centrés et mis à l'échelle, images en hauteurs d'image.
2. Estimations de départ pour quelques focales (6 à 85 degrés) et décalages (0, 0,5 et -0,5
   vertical) : homographie du plan principal, avec ses deux inclinaisons possibles, et POSIT quand
   les points ne sont pas dans un plan.
3. Affinage de l'erreur en pixels par Levenberg-Marquardt depuis chaque départ.
4. Contrôles, puis conversion en caméra orbitale. Les erreurs publiées sont mesurées sur les
   réglages arrondis en `f32`, ceux que le rendu reçoit.

Le nœud ne recalcule que si les paires ou ses réglages changent.

Durée mesurée (version optimisée, `cargo test --release`, 5 passes par cas, médiane) :

| Paires | Sans paire fausse | Avec une paire fausse (au milieu) |
|---|---|---|
| 12 | 1,1 ms | 50 ms |
| 13 | 1,2 ms | 23 ms |
| 64 | 3,9 ms | 64 ms |
| 256 | 14 ms | 38 ms |

Le pire cas dépasse quelques millisecondes : le calcul ne se fait pas sur le fil de rendu en direct.

- En direct, il tourne sur son propre fil. Le nœud garde le dernier projecteur trouvé en attendant
  (canaux et avertissements), et n'est pas prêt (`ready()`) tant qu'un calcul est en cours : le moteur
  le réévalue à chaque passe, même à un instant identique (projet en pause).
- Hors ligne (export vidéo) et pour un instantané (`--snapshot`), il reste synchrone : chaque image
  est la même d'une fois à l'autre. Le drapeau est `Context::synchronous()`, réglé par
  `Engine::set_synchronous` pour l'instantané ; `offline()` ne change pas.

| À trouver | Paires distinctes au moins |
|---|---|
| pose, ou pose et focale (décalage connu) | 4 |
| pose et décalage (focale connue) | 5 |
| tout | 6, dont au moins une hors du plan des autres |

Une façade plate ne peut pas donner la focale et le décalage à la fois : verrouiller l'un des deux.

## Refus

Le nœud ne publie alors aucun canal de caméra, seulement `valid = 0` et `error = -1`, avec la raison
en avertissement. Le Rendu 3D relié revient à ses propres paramètres.

- pas assez de paires distinctes ;
- points du modèle, ou positions sur l'image, alignés ou confondus ;
- tout dans un plan avec focale et décalage libres ;
- indéterminé : 1 px d'erreur déplacerait le projecteur de plus de 10 % de sa distance. Cas
  typique : façade plate vue de face avec focale libre, où focale et distance se compensent ;
- ambigu : deux projecteurs distincts à moins de 1 px (ou 1,5 fois l'erreur du meilleur) ;
- scène derrière le projecteur ou image en miroir : seule la scène inversée convient ;
- champ vertical hors de 1 à 150 degrés, ou décalage de plus de 2 images ;
- une paire si fausse que rien ne convient : elle est nommée.

Un résultat dont l'erreur moyenne dépasse `tolerance` (5 px par défaut) est publié pour être
regardé, avec `valid = 0` et un avertissement.

La paire suspecte est celle dont le retrait met toutes les autres d'accord, pas celle qui a la plus
grande erreur : une paire fausse tire aussi le projecteur loin des bonnes. Il faut assez de paires
pour qu'il reste de la redondance sans elle.

Limite : avec des points tous dans un plan, une image en miroir correspond exactement à un
projecteur placé de l'autre côté du plan. Rien dans les paires ne le distingue d'une
rétroprojection : vérifier la position affichée sur le nœud.

## Pose exacte

`Camera::orbit` borne l'élévation à 89 degrés et l'entrée `camera` le champ à 5 à 120 degrés. Un
projecteur au plafond vise pourtant droit vers le bas, et une longue focale passe sous 5 degrés. Le
nœud publie donc `exact_camera = 1` : les nœuds 3D utilisent alors `Camera::orbit_exact`, dont le
vecteur haut vient des angles et reste défini à la verticale, et un champ de 0,1 à 175 degrés. Sans
ce canal, rien ne change. La cible est placée sur l'axe de l'optique, à la profondeur moyenne des
points et à au moins 0,1.

Conséquences :

- relier la sortie à l'entrée `camera`. Lier les canaux un par un aux paramètres d'une Caméra 3D
  remet les bornes de ces paramètres ;
- le SSAO prend la même borne que le Rendu 3D : 0,1 à 175 degrés avec la pose exacte, 5 à 120 sinon ;
- `near` et `far` restent des réglages du Rendu 3D, à adapter à la distance du projecteur.

## Interface

**Fenêtre du modèle.** Bouton « Caler sur la façade... » du nœud ou d'un Rendu 3D. Depuis un Rendu 3D
sans projecteur calé, le nœud est créé et relié à `camera`, à la place de ce qui s'y trouve, en un
seul pas d'annulation. Clic : point sur le sommet visible le plus proche. Glisser : tourner. Clic
droit : vol de la fenêtre Cadrage (le clic gauche y sert au vol, ici il choisit).

**Croix sur la sortie.** Le nœud est une cible du mode mapping, dans la fenêtre de sortie (M) comme
dans la visionneuse. Un clic à un endroit libre place le point sélectionné, sinon le premier à placer,
et le pointeur en porte le numéro. Un Rendu 3D sélectionné au démarrage du mode vaut pour son
projecteur calé.

Choix d'architecture :

- le module est déclaré par `framing.rs` et sa fenêtre vit dans `Framing`, qui a déjà tout ce qu'il
  faut dans l'application : bouton du panneau, nœuds à évaluer, clavier, dessin ;
- la fenêtre et les croix sont dessinées par deux parties de l'application. Ce qu'elles partagent
  (sélection, solveur, arêtes) est dans la mémoire d'egui : `shared.rs` ;
- toute écriture passe par `points::edit`, qui relit la liste dans le graphe, la change et l'écrit.
  Un geste retrouve ses points par leur rang et leur sommet : une liste changée entre-temps (MCP,
  annulation) n'est jamais écrasée par une copie, et un point disparu n'en déplace pas un autre ;
- croix et fil de fer sont peints par egui par-dessus l'image. Ils n'entrent dans aucune texture du
  moteur, donc ni dans NDI, ni dans Spout, ni dans un export. Un test compare l'image de sortie avec
  et sans eux.

Modèle lourd :

- `Capture` copie sommets et indices par tranches de 1,5 million par image ;
- le choix d'un sommet, la recherche des arêtes et le solveur tournent sur un autre fil (`Latest`) ;
- le dessin reprend les tampons GPU déjà créés par le Rendu 3D ;
- le fil de fer garde les 4000 arêtes les plus longues parmi les plis et les bords. Un nuage de points
  est montré par 3000 points au plus ;
- une géométrie déformée de plus de 200 000 points est laissée de côté et la fenêtre le dit : appliquer
  ses déformations bloquerait l'interface.
