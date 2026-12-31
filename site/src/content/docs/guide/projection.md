---
title: Projection
description: "Caler une projection sur une surface : coin 4 points, grille de déformation, éditeur de surfaces, masque dessiné, fondu entre projecteurs, mode mapping sur la sortie et assistant multi-projecteurs."
sidebar:
  order: 15
---

Le vidéo-mapping consiste à faire épouser à l'image la surface sur laquelle elle est projetée : un mur, un écran de travers, une boîte, une façade. Projekt fournit cinq nœuds pour cela, un mode de calage qui travaille directement sur la fenêtre de sortie, et un assistant pour découper une image sur plusieurs projecteurs.

## Choisir le nœud

| Nœud | Pour | Ce qu'il fait |
|---|---|---|
| **Coin 4 points** (`texture.corner_pin`) | une surface plane vue de biais | déforme l'image en perspective sur un quadrilatère |
| **Grille de déformation** (`texture.grid_warp`) | une surface courbe ou irrégulière | déforme l'image avec une grille de points de contrôle |
| **Masque dessiné** (`texture.mask_shape`) | découper une zone : fenêtre, porte, objet | masque l'image dans un contour tracé à la main |
| **Fondu de bord** (`texture.edge_blend`) | le recouvrement entre deux projecteurs | adoucit un bord de l'image pour qu'il se fonde dans le voisin |
| **Surfaces** (`texture.surfaces`) | plusieurs zones d'une même sortie | une source, une forme et une opacité par surface ([éditeur de surfaces](#éditeur-de-surfaces)) |

Ces nœuds se chaînent : une source (une **Vidéo**, un **Texte**), puis un ou plusieurs de ces nœuds, puis une **Sortie écran**. L'ordre compte : le calage se règle sur la sortie du nœud, et un nœud qui déforme l'image placé après lui le décale (voir [Mode mapping sur la sortie](#mode-mapping-sur-la-sortie)).

## Coin 4 points

Chaque coin se règle par une position `(x, y)` en proportion de l'image : `top_left` (haut gauche), `top_right` (haut droit), `bottom_right` (bas droit) et `bottom_left` (bas gauche). Par défaut, ils sont aux quatre coins de l'image (0,0), (1,0), (1,1) et (0,1) : rien ne change. Les valeurs peuvent sortir de l'intervalle 0 à 1 (de -2 à 3) pour dépasser du cadre.

| Paramètre | Ce qu'il fait |
|---|---|
| `quality` | Rapide (1 point), Moyenne (4 points) ou Haute (16 points) : le nombre d'échantillons par pixel, pour lisser les bords. Haute est la valeur par défaut |
| `mask` | rend transparent ce qui est hors du quadrilatère (actif par défaut) |

Exemple : caler une image sur une surface de travers.

1. Reliez votre source à un **Coin 4 points**.
2. Reliez-le à la **Sortie écran**, en plein écran sur le projecteur.
3. Réglez les quatre coins un par un, ou en mode mapping, jusqu'à ce que l'image épouse la surface. Par exemple, pour un trapèze : `top_left` (0.15, 0.1), `top_right` (0.85, 0.0), `bottom_right` (1.0, 1.0), `bottom_left` (0.0, 0.9).
4. Enregistrez : le réglage fait partie du projet.

Les coins se modulent aussi : un canal peut faire danser l'image sur son quadrilatère.

## Grille de déformation

La grille est un réseau de points de contrôle que vous déplacez pour épouser une surface courbe.

| Paramètre | Ce qu'il fait |
|---|---|
| `cols` et `rows` | nombre de colonnes et de lignes de points, de 2 à 17 (3 par défaut) |
| `points` | les positions des points, chacune entre -2 et 3 |
| `interpolation` | **Linéaire** (par défaut) : la déformation est linéaire entre les points. **Lisse (bicubique)** : la courbe passe par chaque point et adoucit l'ensemble |
| `subdivision` | finesse du maillage, de 4 à 64 (16 par défaut) : plus il est fin, plus la déformation est douce, au prix du calcul |
| `mask` | transparent hors de la surface (actif par défaut) |
| `show_grid` | affiche la grille par-dessus l'image, pour la voir pendant le calage |

Si vous changez `cols` ou `rows` et que le nombre de points ne correspond plus, les points sont rééchantillonnés et un avertissement le signale. Le réglage se fait le plus simplement en mode mapping : glissez les points sur la sortie.

## Masque dessiné

Le masque est un contour fermé, tracé point par point, qui découpe une région de l'image.

| Paramètre | Ce qu'il fait |
|---|---|
| `points` | les sommets du contour, jusqu'à 256 points, chacun entre -1 et 2 : le contour peut dépasser du cadre |
| `smooth` | de 0 (polygone, angles vifs) à 1 (courbe lisse qui passe par les points) |
| `feather` | adoucissement du bord, de 0 (bord net) à 0,25 |
| `invert` | inverse la zone : on garde l'extérieur du contour |
| `opacity` | opacité du masque, de 0 à 1 |

L'entrée est optionnelle :

- **avec une image reliée** : la sortie est cette image, masquée (transparente hors du contour) ;
- **sans entrée** : la sortie est le masque seul, blanc dans la forme et transparent ailleurs. Utile pour voir ou régler la forme.

Le contour se remplit en règle « pair-impair » : là où deux boucles du contour se croisent, il y a un trou. Un masque avec moins de 3 points ne découpe rien.

## Fondu de bord

Quand deux projecteurs se recouvrent, le bord commun est deux fois lumineux. Le fondu de bord fait une rampe douce sur chaque côté de l'image, pour que le recouvrement ne se voie pas.

| Paramètre | Ce qu'il fait |
|---|---|
| `left`, `right`, `top`, `bottom` | largeur du fondu sur chaque bord, de 0 à 0,5 (fraction de l'image). 0 : pas de fondu sur ce bord |
| `curve` | forme de la rampe, de 0,1 à 4 (1 par défaut) |
| `gamma` | gamma du projecteur, de 1 à 3 (2,2 par défaut) : la compensation qui fait que deux rampes complémentaires donnent une lumière uniforme |
| `black_level` | relève les noirs des zones de fondu, de 0 à 0,2 (0 par défaut). N'agit que dans les zones de fondu |
| `show_zones` | assombrit l'image et colore les zones de fondu (rouge là où le poids est 0, vert là où il est 1), pour les repérer |

Un bord sans fondu (largeur 0) reste net.

## Éditeur de surfaces

Le nœud **Surfaces** (`texture.surfaces`) réunit toutes les surfaces d'une sortie : quadrilatères, triangles, ellipses, polygones et grilles. Chacune a sa source (entrées 1 à 8), sa région dans cette image, son opacité, son bord adouci et son mode de fusion. L'entrée **Canaux** pilote l'opacité de chaque surface, par son nom ou par son rang.

### Coin 4 points, Grille ou Surfaces

| Cas | Nœud conseillé |
|---|---|
| Une seule surface plane, image entière | **Coin 4 points** : le plus direct, ses coins se modulent par des canaux |
| Une seule surface courbe ou irrégulière, image entière | **Grille de déformation** |
| Plusieurs zones à remplir (fenêtres, portes, faces d'un objet), chacune avec son image | **Surfaces** : un seul nœud au lieu d'une chaîne Coin 4 points, Masque et Composite par zone |

Les nœuds **Coin 4 points** et **Grille de déformation** restent inchangés.

### Exemple : une façade à fenêtres

1. Reliez une image ou une vidéo à l'entrée 1 d'un nœud **Surfaces**, et le nœud à une **Sortie écran** en plein écran sur le projecteur.
2. Dans ses paramètres, **Disposition de départ** : choisissez les **Colonnes**, les **Lignes** et l'**Espacement**, puis **Ajouter 15 quadrilatères** (le nombre suit vos réglages). **Découper l'image entre eux** donne à chaque fenêtre sa part de l'image.
3. Cliquez **Caler à la souris** : la visionneuse montre tous les contours. Cliquez une surface, puis glissez ses coins sur la vraie fenêtre.
4. Dans la liste du panneau, renommez, masquez, réordonnez, cherchez une surface. La surface choisie dans la liste est celle du mode mapping.
5. Réglez sa source, sa région, son opacité, son adoucissement et sa fusion sous **Surface choisie**.

![Le mode mapping sur une façade : toutes les surfaces sont tracées, la surface choisie montre ses points](../../../assets/guide/surfaces.png)

Avec une caméra, les fenêtres peuvent aussi être posées directement sur une photo de la façade : voir [Calibrer avec une caméra](../calibrage-camera/#poser-les-surfaces-sur-la-photo).

### Commandes du mode mapping sur les surfaces

| Commande | Effet |
|---|---|
| Clic | choisit une surface ; un second clic au même endroit prend celle du dessous |
| **Maj** + clic ou rectangle | plusieurs points |
| Glisser | déplace les points choisis ou la surface, avec aimantation sur les points et les bords des autres surfaces et sur les bords et le centre de la sortie |
| **Ctrl** pendant un geste | suspend l'aimantation ; **S** la coupe ou la remet |
| Clic droit | actions : dupliquer, verrouiller, ordre, supprimer, ajouter un point à un polygone |
| **N**, **Ctrl+D**, **Suppr** | ajouter un quadrilatère, dupliquer, supprimer |
| **Page préc.** / **Page suiv.** | avancer ou reculer (avec **Maj** : tout devant, tout derrière) |
| **L** | verrouiller : la surface se choisit mais ne bouge plus |
| Flèches | un pixel de la sortie (avec **Maj** : un dixième) |

Le bouton **Surface** de la barre du mode ajoute un quadrilatère, un triangle, une ellipse, un polygone ou une grille. Un geste complet est une seule annulation.

Une surface pliée ou aplatie n'est pas dessinée et le nœud l'annonce par un avertissement, sans figer le reste. Un triangle ne corrige pas la perspective : pour cela, utilisez un quadrilatère.

## Mode mapping sur la sortie

Le mode mapping cale la projection directement sur l'image, à la souris et au clavier, sans passer par les paramètres. Les poignées s'affichent soit sur la fenêtre de sortie, soit sur la visionneuse de la fenêtre principale.

**Entrer dans le mode** : appuyez sur **M** dans la fenêtre de sortie (les poignées s'affichent sur cette fenêtre), ou cliquez sur le bouton **Mode mapping** de l'onglet Visionneuse (les poignées s'affichent sur la visionneuse). Le plus direct : sélectionnez le nœud de calage et cliquez sur **Caler à la souris** en haut de ses paramètres, la visionneuse s'ouvre avec les poignées de ce nœud. Le bouton est grisé tant que le nœud n'est relié à aucune **Sortie écran**. Le mode s'applique à une sortie à la fois, sur une seule de ces deux surfaces : **M** dans la fenêtre de sortie y ramène les poignées.

**Sur la visionneuse**, le mode affiche l'image de la sortie calée (celle déjà en mode, sinon la sortie ouverte, sinon la première), avec ses bandes noires si son format diffère de celui du panneau. Les poignées, les clics et les touches sont les mêmes que sur la fenêtre de sortie, sans ouvrir cette fenêtre. Les touches ne vont au mode que si aucun champ de texte n'a le clavier ; un clic hors de l'image (en-tête, autres panneaux) ne touche pas aux poignées. Le bouton **Mode mapping** quitte le mode.

**En vue de performance** (F10), le mode mapping est indisponible : la fenêtre de sortie continue d'afficher l'image, mais **M** et le bouton de la visionneuse n'ouvrent pas le mode, un mode déjà actif se ferme, et les poignées, les flèches, Ctrl+Z / Ctrl+Y ne modifient rien tant que la vue est active.

**La cible** : c'est le dernier nœud sélectionné s'il fait partie des nœuds de calage en amont de la sortie (Coin 4 points, Grille de déformation, Masque dessiné, Fondu de bord, Surfaces, et le [Projecteur calé](../calage-3d/)), sinon le plus proche de la sortie. **Tab** passe à la cible suivante. Une bannière en haut de la fenêtre (ou de la visionneuse) indique la cible.

| Commande | Effet |
|---|---|
| Clic sur un point | sélectionne ce point. **Maj** : ajoute ou retire le point de la sélection |
| Glisser un point | déplace la sélection. Un geste complet est une seule annulation |
| Clic sur un trait | Grille : sélectionne les deux extrémités du trait. Coin 4 points et masque : sélectionne tout le contour, qui se déplace entier |
| Glisser un bord de fondu | règle la largeur de ce bord |
| Glisser dans le vide | sélection par rectangle. **Maj** : ajoute au rectangle |
| Double-clic sur le trait d'un masque | ajoute un point sur ce trait |
| Clic droit sur un point d'un masque | retire ce point (trois points restent au minimum) |
| **Suppr** | retire le point sous le pointeur, sinon la sélection (masque) |
| Flèches | déplace la sélection d'un pixel de la sortie. Avec **Maj**, un dixième de pixel. Une rafale de flèches (touche maintenue, ou appuis rapprochés de moins de 0,6 s sans autre action entre eux) est une seule annulation ; des appuis plus espacés s'annulent un par un. Une flèche qui ne déplace rien (aucune sélection, point en butée) n'ajoute rien à l'historique |
| **G** | affiche la mire (fond noir, lignes blanches, cadre) à la place de l'image |
| **Ctrl+Z** / **Ctrl+Y** (ou **Ctrl+Maj+Z**) | annule / refait, tant que le mode est actif dans cette fenêtre (dans la fenêtre principale, ces raccourcis marchent toujours) |
| **Échap** ou **M** | quitte le mode. Échap quitte le mode avant de quitter le plein écran. Sur la visionneuse : **Échap** ou le bouton **Mode mapping** |

Quelques précisions :

- Les poignées ne s'affichent que sur l'interface (fenêtre de sortie ou visionneuse). Elles ne vont pas dans le rendu : ni NDI, ni Spout, ni export ne les voient.
- La mire ne change rien au projet : elle remplace seulement l'image à l'écran.
- Si un nœud qui déforme ou déplace l'image (recadrage, miroir, transformation, autre calage) se trouve entre la cible et la sortie, la bannière le signale : le calage sera décalé.

## Assistant multi-projecteurs

Pour une image trop large pour un seul projecteur, l'assistant la découpe sur plusieurs projecteurs côte à côte, avec un fondu sur chaque recouvrement.

1. Sélectionnez un nœud qui produit une texture, puis ouvrez le menu **Projection** > **Assistant multi-projecteurs…** (l'entrée est grisée sans texture sélectionnée).
2. Réglez :
   - **Nombre de projecteurs** : de 2 à 8 ;
   - **Disposition** : horizontale ou verticale ;
   - **Recouvrement** : de 0 à 0,5 (0,15 par défaut), la part d'une image de projecteur partagée avec son voisin ;
   - **Écran** de chaque projecteur : l'un des écrans détectés, ou aucun.
3. Cliquez **Créer**.

En vue de performance, l'assistant ne s'ouvre ni ne s'applique.

L'assistant insère en une seule annulation un composant **Projecteurs**. Pour chaque projecteur N, il crée une chaîne :

- **Découpe N** (`texture.crop`) : la part de l'image que ce projecteur montre ;
- **Fondu N** (`texture.edge_blend`) : le fondu sur les bords intérieurs, de la largeur du recouvrement ;
- **Calage N** (`texture.grid_warp`) : une grille neutre, à déformer ensuite ;
- **Projecteur N** (**Sortie écran**) : sur l'écran choisi.

Les tuiles couvrent l'image entière : le premier projecteur commence à 0, le dernier finit à 1. Le bord extérieur de la première et de la dernière tuile n'a pas de fondu.

Ensuite, calez chaque projecteur : entrez en mode mapping sur sa **Projecteur N**, puis **Tab** passe de son **Calage N** à son **Fondu N**. Pour un fondu, la bannière signale que le calage qui le suit le déforme : réglez le calage d'abord, puis vérifiez le fondu avec la mire.

## Conseils de calage

1. **Commencez par la mire (G)**. Elle montre les bords, la géométrie et les zones de recouvrement sans le contenu. Faites-le sur le projecteur réel, pas seulement sur l'écran de l'éditeur.
2. **La géométrie d'abord.** Le Coin 4 points règle la perspective générale, la Grille de déformation corrige les défauts fins. Un calage grossier avec peu de points suffit souvent.
3. **Qualité.** Gardez Haute (16 points) pour le spectacle : c'est la valeur par défaut.
4. **Recouvrement.** Activez `show_zones` sur le fondu pour voir où chaque projecteur commence et finit, et ajustez les largeurs jusqu'à ce que la zone de recouvrement se fonde.
5. **Gamma.** Réglez le `gamma` sur celui de votre projecteur (2,2 par défaut). C'est lui qui rend la lumière du recouvrement uniforme.
6. **Niveau de noir.** Relevez `black_level` par petites valeurs, à l'œil, sur un fond noir. Il n'agit que dans les zones de fondu, le reste de l'image n'en est pas changé.
7. **Enregistrez** après chaque session de calage : les coins, les points, les masques et les fondus font partie du projet.
