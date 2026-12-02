---
title: Questions fréquentes et dépannage
description: Écran noir, vidéo qui ne lit pas, pas de son analysé, SmartScreen, et autres problèmes courants.
sidebar:
  order: 10
---

Pour chaque problème : ce que vous voyez, la cause probable, et quoi faire. Commencez toujours par regarder les **notifications** en bas à droite et la **barre d'état** : elles disent souvent ce qui ne va pas.

## L'image est noire

Vérifiez dans cet ordre :

1. **Y a-t-il un nœud Sortie écran ?** Sans lui, rien n'est affiché en plein écran. Ajoutez-en un (Tab, `output`).
2. **Est-il relié ?** Un fil doit aller de votre image jusqu'à son entrée `input`.
3. **Le temps tourne-t-il ?** En pause (Espace), l'image reste figée. Appuyez sur Espace.
4. **Un nœud est-il en erreur ?** Un nœud fautif affiche un message. Un shader avec une faute garde sa dernière image valide, ou reste noir s'il n'en a jamais eu : lisez l'erreur, corrigez la ligne.
5. **Les valeurs sont-elles à zéro ?** Un `factor` de Mélange à 0 ou une `opacity` à 0 cachent l'image. Cliquez sur les nœuds un à un en remontant depuis la sortie : l'aperçu de chaque nœud montre où l'image disparaît.
6. **Le moteur graphique pose-t-il problème ?** Lancez `projekt --info` (`./projekt.sh --info` sous Linux). Si ça échoue, mettez à jour le pilote de la carte graphique, puis essayez un autre moteur avec `PROJEKT_BACKEND` (voir [Sortie et performance](../sortie-performance/)).

**Cas particulier : un exemple Soleil noir ou orange.** La vidéo `soleil.mp4` n'est pas fournie : voir [Exemples fournis](../exemples/).

## La vidéo ne se lit pas

- **Le chemin est-il bon ?** `file` est relatif au dossier du projet. Si vous avez déplacé le projet sans la vidéo, le nœud signale « fichier introuvable ». Mettez la vidéo à côté du fichier `.projekt`, ou déposez-la de nouveau dans l'éditeur.
- **Le format** : H.264 (mp4) passe presque toujours. Les formats rares peuvent échouer.
- **Essayez le décodage logiciel.** Dans le nœud **Vidéo**, réglez `acceleration` sur « Logiciel » : le processeur décode au lieu de la carte graphique. C'est plus lourd mais plus sûr.
- **Vidéo saccadée en 4K** : une vidéo 4K demande beaucoup. Gardez `acceleration` sur « Auto » pour profiter de la carte graphique, ou utilisez une version 1080p.
- **Sous Windows**, le dossier de Projekt doit contenir les DLL de la vidéo (`avcodec`, `avformat`...), à côté de `projekt.exe`. Si vous n'avez copié que `projekt.exe`, recopiez l'archive entière.
- **Sous Linux**, la vidéo passe par ffmpeg, qui doit être installé.

## Pas de son analysé (les valeurs audio restent à zéro)

Le nœud **Analyse audio** écoute le **son joué par la machine** (la « sortie système »). Il ne lit rien lui-même et ne joue rien.

1. **Un son est-il joué ?** Lancez un morceau dans un lecteur. Les valeurs doivent bouger.
2. **Le nœud écoute-t-il le bon endroit ?** Dans le panneau du nœud, la liste « Son à analyser » (paramètre `device`) doit être sur « sortie système » ou sur la sortie qui joue le son.
3. **Le gain est-il à zéro ?** Le paramètre `gain` doit être supérieur à 0 (1 par défaut).
4. **Carte son externe (interface USB, sortie dédiée).** Si la musique sort par une carte externe et que Windows garde autre chose comme sortie par défaut, « sortie système » ne l'entend pas. Dans la liste « Son à analyser », choisissez **« sortie : <nom de la carte> »**. Les étapes complètes sont dans la section [Son et Ableton](../../musique/).
5. **Pas de lecteur séparé ?** Un nœud **Analyse audio** peut aussi analyser un fichier : réglez `source` sur « Fichier » et choisissez le fichier. Mettez `muted` si vous ne voulez pas l'entendre.

6. **Ableton en pilote ASIO ?** Le son envoyé à la carte par un pilote ASIO contourne le mélangeur Windows : le loopback ne le voit pas. Écoutez une entrée de la carte reliée à une sortie par un câble, ou la source Ableton (Projekt Link) de la prochaine version. Détails dans [Carte son externe](../../musique/carte-son-externe/#ableton-en-asio).

Si la carte a été débranchée, son nom affiche « (indisponible) » : rebranchez-la et reprenez-la dans la liste.

## Envoyer un journal

Pour demander de l'aide sur un problème de son (ou autre), joignez le journal de Projekt : menu **Aide**, **Ouvrir le journal** (fichier `projekt.log`), ou **Copier le diagnostic audio** pour coller la partie audio dans un message. Il ne contient ni contenu de projet ni clé, et le nom d'utilisateur des chemins est masqué. Détails dans [Carte son externe](../../musique/carte-son-externe/#envoyer-un-journal).

## Windows : « Windows a protégé votre ordinateur » (SmartScreen)

Le programme n'est pas encore connu de Windows. Cliquez sur **Informations complémentaires**, puis **Exécuter quand même**. Détails sur la page [Installer Projekt](../installer/).

## Le projet est lent

Voir [Sortie et performance](../sortie-performance/) : le panneau Performance montre le nœud le plus coûteux. Les coupables habituels sont un grand flou, la 3D avec beaucoup d'objets, une vidéo 4K, une résolution de projet trop haute.

## Le plein écran n'est pas sur le bon écran

Dans le menu **Sortie**, choisissez l'écran de chaque nœud Sortie écran (paramètre `screen`). Si l'écran n'apparaît pas dans la liste, cliquez sur **Détecter les écrans**.

## J'ai fait une erreur

**Ctrl+Z**, autant de fois que nécessaire. Le menu Édition donne aussi Annuler et Rétablir.

## Un projet ne s'ouvre pas ou un nœud est « inconnu »

Le projet vient peut-être d'une version plus récente de Projekt. Mettez Projekt à jour (voir [Installer Projekt](../installer/)).

## Où demander de l'aide ?

Appuyez sur **F1** dans Projekt pour la liste des raccourcis. Pour le reste, la section [Contribuer](../../developpeurs/) explique comment signaler un problème.
