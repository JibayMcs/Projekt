# Calques Photoshop (`texture.image_layers`)

Équivalent du Photoshop In : lit un fichier `.psd` et sort l'image fusionnée, un calque ou un groupe.

## Réglages

| Paramètre | Rôle |
|---|---|
| `file` | Fichier PSD (relatif au dossier du projet, rechargé à chaud). |
| `layer` | Vide : image fusionnée. Sinon `Groupe/Calque` (chemin exact) ou un nom seul. En cas d'homonymes, le plus haut dans la pile gagne. |
| `crop` | Désactivé : le calque garde sa position dans le document. Activé : recadré sur ses pixels non transparents, y compris ceux qui débordent du document. |
| `fit` | Cadrage dans la sortie, comme `texture.image`. |

La liste des calques est affichée sur le nœud (60 premiers) et donnée par `describe_node` (`details.layers`), une fois le fichier lu.

## Pourquoi un lecteur maison

La crate `psd` (0.3.5, dernière publication en janvier 2024, MIT/Apache-2.0) a été écartée :

- elle découpe les octets sans vérifier les bornes, un fichier tronqué la fait paniquer ;
- la compression ZIP est `unimplemented!`, or c'est celle des calques 16 bits de Photoshop.

`crates/projekt-engine/src/psd.rs` lit le nécessaire avec un curseur borné, des tailles limitées avant allocation (`try_reserve`) et aucune dépendance nouvelle (`flate2` était déjà là). Il est en Rust pur, donc sans effet sur la compilation `x86_64-pc-windows-gnu`.

## Pris en charge

- PSD version 1, RVB et niveaux de gris, 8 et 16 bits (calques dans le bloc `Lr16`).
- Canaux bruts, RLE (PackBits), ZIP avec ou sans prédiction.
- Groupes, visibilité, opacité et opacité de fond, masques de fusion raster, masques d'écrêtage.
- Modes : normal, transfert (groupes), produit, superposition, incrustation, lumière tamisée, lumière crue, obscurcir, éclaircir, densité couleur - et +, densité linéaire - et +, différence, exclusion, soustraction, division.

Refusés avec un message : PSB, CMJN, Lab, couleurs indexées, bichromie, multicanal, bitmap, 32 bits, plus de 2 Go, plus de 8192 x 8192 pixels (ou la limite du GPU), plus de 16 niveaux de groupes.

## Limites

- Les autres modes de fusion (teinte, saturation, couleur, luminosité, fondu, lumière vive, linéaire ou ponctuelle, mélange maximal, couleur plus claire ou plus foncée) sont fusionnés en mode normal.
- Effets de calque, calques de réglage, masques vectoriels, options de fusion avancées : ignorés. Les textes, formes et objets dynamiques s'affichent avec les pixels enregistrés dans le fichier.
- L'image fusionnée est celle enregistrée par Photoshop (option « Maximiser la compatibilité ») : sans elle, choisir un calque ou un groupe.
- Le calque ou le groupe choisi s'affiche même s'il est masqué dans le document (ses parents aussi sont ignorés) ; les calques masqués à l'intérieur d'un groupe restent masqués. Son opacité et son masque s'appliquent, pas ceux de ses parents. Un calque choisi seul sort sans les calques écrêtés sur lui, et un calque écrêté sort sans écrêtage.

## Fonctionnement

Le fichier est lu et composé sur un fil séparé, seulement quand le fichier (`files::stamp`), le calque ou `crop` change ; l'image précédente du même fichier reste affichée pendant ce temps. Comme `texture.image`, les valeurs sont envoyées au GPU sans conversion de couleur, en alpha non prémultiplié (`Rgba16Float` pour un document 16 bits). La composition se fait dans l'espace du document, comme Photoshop.

## Tests

Les PSD sont fabriqués octet par octet (`psd::fixtures`) : toutes les profondeurs et compressions, liste et recherche, groupe, recadrage, modes et écrêtage, fichiers tronqués à chaque longueur et abîmés octet par octet.
