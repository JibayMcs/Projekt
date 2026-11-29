---
title: Installer Projekt
description: Installer Projekt sous Windows ou Linux, et le garder à jour.
sidebar:
  order: 2
---

Il n'y a pas d'installateur. Vous téléchargez une archive, vous la décompressez, et c'est prêt. Projekt n'écrit presque rien ailleurs : seulement ses préférences (par exemple le choix de vérifier les mises à jour) dans son dossier de configuration (`~/.config/projekt` sous Linux), et, pendant une mise à jour, un dossier temporaire à côté de son dossier, supprimé ensuite.

Les archives sont sur la page [Téléchargements](../../telechargements/).

## Windows

**Ce qu'il faut :** Windows 10 ou 11 en 64 bits, et un pilote de carte graphique récent (DirectX 12 ou Vulkan). Le plus simple : installer le dernier pilote du fabricant de votre carte (NVIDIA, AMD ou Intel).

1. Téléchargez l'archive Windows.
2. Faites un clic droit dessus, puis « Extraire tout ». Choisissez un dossier simple, par exemple `C:\Projekt`.
3. Gardez les dossiers tels quels. Le programme a besoin des fichiers qui sont à côté de lui (les DLL de la vidéo, les exemples).
4. Double-cliquez sur `projekt.exe`.

### L'avertissement SmartScreen

Au premier lancement, Windows peut afficher « Windows a protégé votre ordinateur ». C'est normal pour un programme qu'il ne connaît pas encore.

1. Cliquez sur **Informations complémentaires**.
2. Cliquez sur **Exécuter quand même**.

Windows s'en souvient ensuite. Si votre antivirus bloque aussi le fichier, ajoutez le dossier de Projekt à ses exceptions.

### Portable avec deux cartes graphiques

Beaucoup de portables ont une carte intégrée (Intel, AMD) et une carte puissante (NVIDIA, AMD). Projekt demande la puissante. Pour vérifier, ouvrez une invite de commandes dans le dossier de Projekt et tapez :

```
projekt.exe --info
```

La ligne affichée donne la carte choisie et le moteur utilisé. Si c'est la carte intégrée, allez dans Paramètres, Système, Affichage, Graphiques, et choisissez « Hautes performances » pour `projekt.exe`.

## Linux

1. Téléchargez l'archive `tar.gz`.
2. Décompressez-la :

   ```
   tar xzf <nom-de-l-archive>.tar.gz
   ```

3. Lancez `./projekt.sh` depuis le dossier obtenu. Ce lanceur indique au programme où trouver les bibliothèques ffmpeg livrées dans `lib/` : lancer `./projekt` directement ne les trouve pas. Le fichier `README.txt` de l'archive résume ces commandes.

Il faut un pilote graphique qui sait faire du Vulkan ou de l'OpenGL (les pilotes standard des distributions suffisent). Pour la vidéo, ffmpeg est utilisé : s'il manque, le message d'erreur du nœud Vidéo vous le dit.

## Vérifier que tout va bien

Dans un terminal (ou une invite de commandes sous Windows) :

```
projekt.exe --version
projekt.exe --info
```

Sous Linux, passez par le lanceur, depuis le dossier de Projekt (voir le `README.txt` de l'archive) :

```
./projekt.sh --version
./projekt.sh --info
```

La première affiche le numéro de version. La seconde affiche votre carte graphique. Si elle affiche une erreur, passez à la page [Questions fréquentes et dépannage](../depannage/).

## Mises à jour automatiques

Projekt vérifie au démarrage s'il existe une version plus récente. S'il y en a une, il vous le propose : vous n'avez pas à retourner sur le site.

- **Rien ne change sans votre accord.** Le logiciel annonce la nouvelle version, et vous décidez.
- **Pour vérifier à la main**, ouvrez le menu **Aide**, puis cliquez sur **Rechercher des mises à jour…**.
- **Pour désactiver la vérification au démarrage**, ouvrez le menu **Aide** et décochez **Vérifier les mises à jour au démarrage**. C'est utile sur un poste de scène sans internet : Projekt ne cherche alors plus rien tout seul, et l'entrée **Rechercher des mises à jour…** reste disponible.

- **Ce que la mise à jour remplace.** Elle remplace le dossier de Projekt. Sous Windows, le plugin `Projekt Link.vst3` et le dossier `Claude` livrés à côté dans l'archive ne sont pas touchés : pour les mettre à jour, retéléchargez l'archive et copiez-les à la main.

Conseil : ne mettez pas à jour juste avant un concert. Faites-le quelques jours avant, et testez vos projets.

## Et ensuite ?

Passez au [premier projet](../premier-projet/).
