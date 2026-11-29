# Deus Ex Solaris - clip Projekt

Clip visuel temps réel pour le morceau **Deus Ex Solaris** (266 s, environ 89 bpm, son lourd à
base de sub). Le Soleil (vidéo NASA SDO en UHD, ultraviolet extrême) est animé par la musique :
caméra qui plonge avec la montée, rayons et à-coups sur les basses, scintillement sur les aigus,
vent solaire en traînées, et un **crâne à peine distinguable dans le plasma** qui ressort sur
la montée et les kicks.

Projekt se pilote par son serveur MCP `projekt` (voir la skill `projekt-vj`). Réponds en
français.

## Fichiers

| Fichier | Rôle |
| --- | --- |
| `deus-ex-solaris.projekt` | le clip (graphe de nœuds) |
| `deus-ex-solaris.wgsl` | copie lisible du code du shader principal (nœud 47) ; le code qui compte est celui du `.projekt` |
| `soleil.projekt` | le projet d'origine, à garder intact (base du clip) |
| `media/soleil.mp4` | vidéo du Soleil, H.264 3840x2160, 25 i/s, 35 s, en boucle |
| `audio/Deus Ex Solaris.mp3` | le morceau |

## Le graphe (ids)

| Id | Nœud | Rôle |
| --- | --- | --- |
| 1 | `audio.analyse` « Musique (sortie système) » | analyse ce que joue la machine, lissage 0.35 |
| 44 | `audio.analyse` « Montée (très lissée) » | niveau très lent (lissage 0.985) : l'énergie du morceau |
| 4 | composant « Source (Soleil ou repli) » | vidéo du Soleil (nœud 7) sur un bruit orangé de repli |
| 11 | composant « Lignes de niveau » | contours de la granulation, sur les médiums |
| 45 | `texture.couleur` « Noir (départ) » | départ de la rétroaction |
| 46 | `texture.retroaction` « Vent solaire » | image précédente du nœud 47 |
| **47** | `texture.shader` « Deus Ex Solaris » | le cœur du clip (a = Soleil, b = vent solaire) |
| 48 | `texture.composite` | ajoute les lignes de niveau (opacité sur les médiums) |
| 49 | `texture.particules` « Éjections » | explosions sur `attaque_basses` |
| 50 | `texture.composite` | ajoute les éjections (opacité sur la montée) |
| 52 | `texture.decalage_chromatique` « Aberration » | sur `attaque_aigus` |
| 53 | `sortie.ecran` « Projecteur » | la sortie |

## Paramètres du shader (nœud 47)

| Param | Canal | Effet |
| --- | --- | --- |
| p1 | montée (44.niveau, échelle 9, décalage -0.1) | zoom vers le Soleil, saturation, éclat, présence du crâne |
| p2 | basses | rayons radiaux |
| p3 | attaque_basses (kick) | à-coup de zoom, flash, crâne révélé |
| p4 | aigus | grain sur la couronne |
| p5 | attaque_aigus (hat) | scintillement |
| p6 | mediums | ondulation du plasma (chaleur) |
| p7 | attaque_mediums (snare) | tranches décalées |
| p8 | aigus lents (échelle 1.6, décalage -0.15) | apogée : virage vers le blanc bleuté |
| c1 | | teinte chaude (couronne) [1, 0.55, 0.15] |
| c2 | | teinte de l'apogée [0.75, 0.85, 1.0] |

Le crâne : fonction `crane()` (distance signée), constante `CRANE` en tête du code
(0 = absent, 1 = marqué ; 0.7 par défaut). Il n'a pas de contour : l'os densifie le plasma, les
orbites, le nez et les dents l'éteignent, un liseré de feu borde les orbites.

## Structure du morceau (analyse du mp3)

| Temps | Section |
| --- | --- |
| 0 - 8 s | intro |
| 8 - 48 s | première partie |
| 50 s | **impact de sub** |
| 50 - 180 s | partie intense (sub vers 80, 100, 134, 150, 172 s) |
| 160 - 180 s | **apogée des aigus** |
| 182 - 232 s | plateau |
| 232 - 262 s | outro |

## Lecture

Par défaut, les analyses écoutent la **sortie système** (loopback WASAPI sous Windows) : lancer
le mp3 dans un lecteur (VLC...) à côté de Projekt. Pour ne pas dépendre de la carte son, on peut
remplacer la source par un nœud `audio.lecteur` sur `audio/Deus Ex Solaris.mp3` (mêmes canaux,
plus `position`) et relier les modulations à ce nœud.

Si la musique sort par une carte son externe, régler le `device` de l'analyse sur
`sortie : <nom de la carte>` (liste « Son à analyser ») au lieu de `sortie système`.

## Règles

- Ne pas modifier `soleil.projekt`.
- Garder le crâne subtil : il doit rester « à peine distinguable » au calme.
- Après toute modification du shader : `get_errors`, puis `snapshot` pour vérifier. Pour juger un
  moment fort sans musique, fixer temporairement `montee` et `kick` dans le code, capturer, puis
  remettre les modulations.
- Mettre à jour `deus-ex-solaris.wgsl` quand le code du nœud 47 change.
- Pistes prévues : caler des moments précis (le crâne qui apparaît sur l'impact de 50 s, l'apogée
  160 - 180 s) avec `audio.lecteur` et son canal `position`, ou avec le projet Ableton du morceau
  par Projekt Link.
