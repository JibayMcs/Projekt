---
title: Calibrer avec une caméra
description: "Mesurer où tombe chaque pixel du projecteur avec un téléphone, une webcam ou une vidéo, poser les surfaces sur la photo de la façade, redresser l'image et régler plusieurs projecteurs."
sidebar:
  order: 16
  hidden: true
---

Projekt projette une suite de motifs, une caméra **immobile** les filme, et Projekt en déduit où tombe chaque pixel du projecteur. La mesure sert ensuite à [poser les surfaces sur la photo](#poser-les-surfaces-sur-la-photo), à [redresser l'image](#redresser-limage) ou à [caler un projecteur en 3D](../calage-3d/). Rien n'est envoyé en ligne.

:::danger[La projection clignote]
Elle peut gêner ou mettre en danger une personne photosensible (épilepsie). Prévenez les personnes présentes avant de la lancer. La vitesse **Lente** clignote moins vite (au plus une fois par seconde, contre 2,5 à la vitesse normale) mais clignote quand même.
:::

:::caution[Pas encore essayé sur de vrais appareils]
Tout a été vérifié en simulation : rien n'a encore été filmé avec un vrai projecteur et un vrai téléphone, ni essayé sur un iPhone ou un Android, ni par câble USB, ni par le point d'accès d'un téléphone, ni avec un Wi-Fi créé par le PC, ni sous Windows. Sous Wayland, le choix de l'écran et le premier plan dépendent du bureau. Faites un essai complet avant de compter dessus sur place.
:::

## Poser la caméra

- Sur un **pied**, ou calée solidement : elle ne doit plus bouger de toute la mesure.
- Toute l'image projetée doit être visible, avec un peu de marge autour.
- Pas de zoom automatique. Verrouiller l'exposition et la mise au point reste préférable.
- Assombrissez le lieu, et ne passez pas devant le projecteur.

## Le déroulé

Ouvrez le menu **Projection** > **Calibrer avec une caméra…**. L'assistant a quatre étapes.

1. **Choisir** : le projecteur à mesurer, puis ce qui filme (téléphone, caméra branchée ou fichier vidéo).
2. **Cadrer** : **Projeter l'image de cadrage** et ajustez la caméra pour voir tout le bord blanc.
3. **Mesurer** : **Lancer la projection**, précédée d'un compte à rebours de 5 secondes. Comptez une vingtaine de secondes en 1920x1080 à la vitesse normale, plus à la vitesse lente. **Bandes plus larges** aide une caméra éloignée ou peu nette.
4. **Vérifier** : en vert la zone mesurée, en orange les endroits douteux, avec un verdict et des conseils. **Projeter la mire de contrôle** : chaque croix numérotée de la photo doit tomber sur le même numéro projeté. **Enregistrer la mesure**.

**Échap** arrête la projection et rend l'image du spectacle. La projection s'arrête aussi si l'écran est débranché ou change de résolution, ou si l'ordinateur ne suit plus le rythme.

Les mesures sont rangées dans le dossier `calibration` à côté du projet (enregistrez d'abord le projet). Une mesure non enregistrée n'est pas perdue en silence : Projekt la garde et le signale à la fermeture.

![L'étape Vérifier : la photo de la façade, la zone mesurée en vert et le verdict](../../../assets/guide/calibrage-verification.png)

## Avec un téléphone, par QR code

Aucune application à installer : scannez le QR code avec l'appareil photo, la page s'ouvre dans le navigateur et guide le tournage. La vidéo part toute seule vers l'ordinateur à la fin ; gardez la page ouverte et l'écran allumé.

Le téléphone et l'ordinateur doivent se voir sur un réseau. Un Wi-Fi public ou d'invités les en empêche souvent.

### Sans Wi-Fi

| Solution | Ce qu'il faut faire |
|---|---|
| **Câble USB** (partage de connexion) | Branchez le téléphone, activez le partage de connexion USB, puis choisissez le réseau **Partage de connexion USB** |
| **Point d'accès du téléphone** | Activez-le et connectez-y l'ordinateur. Les Android récents sont affichés comme un simple « Wi-Fi » |
| **Réseau créé par l'ordinateur** (Linux) | Bouton **Pas de réseau commun ?** puis **Créer le Wi-Fi**. Rien ne change avant votre accord : la connexion en cours est coupée, puis rétablie à la fermeture. Il faut NetworkManager. Scannez d'abord le QR code du Wi-Fi, puis celui de la page |
| **Windows** | Projekt ne crée pas le réseau : il ouvre la page « Point d'accès sans fil mobile » pour le faire à la main |

Si le téléphone signale un réseau sans internet, choisissez d'y rester connecté, sinon coupez ses données mobiles le temps de l'envoi. Si la page ne s'ouvre pas, autorisez Projekt dans le pare-feu.

![L'étape du téléphone : le QR code de la page et le choix du réseau](../../../assets/guide/calibrage-telephone.png)

La page n'est pas chiffrée (HTTP) : quelqu'un qui écoute le même réseau peut voir la vidéo. Le lien vaut pour une seule vidéo et une heure.

## Avec une webcam ou une caméra branchée

La mesure se fait toute seule, motif par motif. Choisissez la **Caméra** ; un voyant dit si l'image est trop sombre ou trop claire. Certains Android (14 QPR1 ou plus récent, si le fabricant l'a activé) se branchent en webcam USB (option **Webcam** dans les options USB) ; si le choix n'apparaît pas, utilisez le QR code.

## Avec un fichier vidéo

Démarrez l'enregistrement sur n'importe quel appareil, lancez la projection, arrêtez, copiez la vidéo sur l'ordinateur et choisissez-la. Gardez l'écran, la vitesse et les bandes de la projection filmée.

## Poser les surfaces sur la photo

À l'étape **Vérifier**, **Poser les surfaces…** ouvre la photo de la façade. Les formes que vous gardez sont écrites dans un nœud [Surfaces](../projection/#éditeur-de-surfaces) et tombent au bon endroit dans l'image projetée.

- Projekt propose les formes à quatre côtés qu'il trouve. Sur une façade chargée (briques, ferronneries, ombres, reflets), il se trompe et en oublie : vérifiez chacune, puis **Tout garder** ou **Tout refuser**.
- **Dessiner** : glissez un rectangle ou cliquez les quatre coins d'une fenêtre.
- Sur un mur qui n'est pas plat, une **Grille** est conseillée ; l'écart en pixels du projecteur est affiché.
- Un coin hors de la zone mesurée est signalé. Projekt n'invente pas sa position.
- **Poser les surfaces (n)** écrit tout en une seule annulation, sans toucher aux surfaces déjà là.

Si le projecteur a bougé, refaites une mesure puis **Replacer les surfaces…** : les surfaces sont relues sur l'ancienne photo et reportées sur la nouvelle avec quatre points montrés sur les deux photos. C'est juste pour une façade plate : ce qui dépasse ou recule sera décalé.

![Les surfaces posées sur la photo de la façade](../../../assets/guide/facade-surfaces.png)

## Redresser l'image

À l'étape **Vérifier**, **Redresser l'image…** : placez un cadre sur la photo, l'image du projet le remplit et paraît droite **depuis l'endroit de la caméra, et de là seulement**. Le mur peut être plat, en coin ou courbe. **Créer les nœuds** ajoute, en une seule annulation et sans toucher aux nœuds existants, le recadrage, la grille, le fondu s'il en faut un et la sortie, groupés dans un composant.

![La fenêtre Redresser l'image : le cadre posé sur la photo, les deux projecteurs et leur zone partagée](../../../assets/guide/image-redressee.png)

## Plusieurs projecteurs

**Mesurer plusieurs projecteurs…** mesure les sorties l'une après l'autre, les autres au noir, sans bouger la caméra ; le premier est mesuré une seconde fois pour vérifier qu'elle n'a pas bougé. Huit projecteurs au plus. Le fondu entre projecteurs se règle avec le **Gamma des projecteurs** (2,2 par défaut) : zone partagée plus sombre que le reste, augmentez-le ; plus claire, baissez-le.

Limites : le noir d'un projecteur n'est pas noir, la zone partagée reste donc plus claire dans les scènes sombres, et les différences de couleur ou de luminosité entre projecteurs ne sont pas compensées.
