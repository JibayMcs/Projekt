# Nœud Datamosh

Nœud Texture `texture.datamosh` (« Datamosh », catégorie Texture) : reproduit l'effet de
datamoshing. Dans un flux vidéo compressé, on supprime les images clés : le décodeur continue
d'appliquer les vecteurs de mouvement des nouvelles images à l'image précédente, au lieu de
repartir d'une image complète. Les pixels « coulent » le long du mouvement.

## Principe

Le nœud garde dans son état une image **moshée** accumulée. À chaque image :

```
moshée(p) = mélange(entrée(p), moshée_précédente(p - d(p)), figer)
```

où `d(p)` est le mouvement de la nouvelle image (positif vers la droite et le bas, comme les
vecteurs du codec : déplacement du contenu depuis l'image précédente vers la courante).
La première image, un changement de résolution et la réinitialisation sont des images clés :
la moshée vaut alors l'entrée.

## Ports

| Port | Type | Rôle |
|---|---|---|
| `entree` | Texture, obligatoire | image courante (sans lien, le nœud signale une erreur) |
| `mouvement` | Texture, optionnelle | vecteurs de mouvement du codec : la sortie « mouvement » du nœud Vidéo avec l'option « Vecteurs de mouvement » (voir `docs/video-v3.md`) |
| `sortie` | Texture | image moshée, mélangée à l'image réelle selon `melange` |

Avec l'entrée `mouvement`, la grille (cellules de 8 pixels de la vidéo) est étalée sur toute
l'image et lue en filtrage linéaire ; l'échelle vient de la taille de la grille, donc la
résolution de la vidéo et celle du nœud peuvent différer.

**Sans l'entrée `mouvement`**, le mouvement est estimé sur GPU (le nœud marche donc aussi sur
du génératif) en deux passes compute :

1. **appariement de blocs** : pour chaque bloc de 8x8 ou 16x16 pixels, recherche du
   déplacement `d` (rayon 8 pixels, 12 pour les blocs de 16) qui minimise la somme des
   différences de luminance entre le bloc de l'image courante et le bloc décalé de l'image
   précédente (64 échantillons par bloc, légère préférence pour les petits déplacements, donc
   mouvement nul sur les zones plates) ;
2. **lissage** : moyenne 3x3 des vecteurs voisins, dosée par `lissage`.

Les vecteurs estimés sont en pixels de la sortie, au pixel entier près (la grille lissée est
ensuite interpolée linéairement). L'estimation ne capte que des déplacements jusqu'au rayon
de recherche par image : pour de grands mouvements, préférer les vecteurs du codec.

## Paramètres (tous modulables)

| Paramètre | Plage | Effet |
|---|---|---|
| `figer` | 0 à 1 (1) | 0 : image normale (sortie = entrée) ; 1 : plus d'image clé, l'image accumulée ne fait que couler ; entre les deux, l'entrée est réinjectée en partie à chaque image |
| `intensite` | 0 à 2 (1) | facteur sur le mouvement |
| `amplification` | 0 à 20 (1) | second facteur sur le mouvement (le déplacement appliqué est `intensité x amplification x d`) |
| `taille_blocs` | 8 x 8 / 16 x 16 | blocs de l'estimation, et macroblocs de l'injection |
| `melange` | 0 à 1 (0) | part de l'image réelle ajoutée à la sortie, sans toucher à l'image accumulée |
| `injection` | 0 à 1 (0) | probabilité, par bloc et par image, de remplacer le bloc moshé par le bloc de l'image courante (rendu glitch par macroblocs ; tirage déterministe selon le temps) |
| `lissage` | 0 à 1 (0,5) | lissage du mouvement estimé (sans effet avec l'entrée `mouvement`) |
| `reinitialiser` | booléen | tant que vrai, l'image courante est réinjectée (image clé) : à piloter par une impulsion |

## Recette : vidéo du Soleil + datamosh piloté par le kick

1. Nœud **Vidéo** sur la vidéo UHD du Soleil (voir `docs/video-v3.md`), option
   **« Vecteurs de mouvement »** cochée (décodage logiciel). Le défilement des granules et des
   éruptions donne des vecteurs de codec lisibles. Un flux intra seul (ProRes) n'en produit
   pas : le nœud passe alors en estimation GPU si l'entrée n'est pas reliée, ou ne coule pas
   si elle l'est (champ nul).
2. Nœud **Datamosh** : `sortie` de la vidéo vers `entree`, sortie « mouvement » de la vidéo vers
   `mouvement`. Réglages de départ : `figer` 1, `intensite` 1, `amplification` 3 à 6,
   `taille_blocs` 16 x 16, `injection` 0,02, `melange` 0.
3. **Kick** : un nœud Ableton (notes ou niveau) ou Audio (analyse, bande des basses) produit
   une impulsion sur chaque kick. Relier cette impulsion à `reinitialiser` : à chaque coup,
   une image clé est réinjectée et le Soleil « se reforme », puis il se remet à couler
   jusqu'au kick suivant. Pour un retour plus doux, piloter `figer` à la place (par exemple
   1 moins l'enveloppe du kick) : plus le kick est fort, plus l'image réelle revient.
4. Variante glitch : moduler `injection` avec les aigus (hi-hats) pour des blocs d'image
   réelle qui apparaissent par macroblocs, et `amplification` avec le niveau général.
5. Sortie : relier `sortie` à un nœud Sortie écran (ou à un composite si on veut garder
   l'image réelle en dessous).

Sans vidéo, la même chaîne marche sur un nœud génératif (bruit, dégradé animé, particules) :
laisser l'entrée `mouvement` vide, et jouer sur `taille_blocs` et `lissage`.

## Tests

`crates/projekt-engine/src/operateurs/texture_datamosh.rs` :

- `figer` à 0 : la sortie est l'entrée, avec et sans entrée `mouvement` ;
- `figer` à 1 et mouvement constant : l'image accumulée se déplace d'un pixel par image ;
- `reinitialiser` réinjecte l'image clé ;
- sans entrée `mouvement` : le nœud fonctionne, et une image fixe ne coule pas ;
- l'estimation GPU retrouve des translations connues (bruit décalé de (3,-2), (-5,4), (7,5)
  et (0,0), blocs de 8 et de 16 pixels).
