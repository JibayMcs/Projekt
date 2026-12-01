---
title: Installer Projekt
description: Installer Projekt sous Windows ou Linux, et le garder à jour.
sidebar:
  order: 2
---

Sous Windows, un installateur fait tout en quelques clics. Sous Linux, un script `install.sh` fait la même chose. Dans les deux cas, l'installation se fait **pour votre compte seulement**, sans droits administrateur : c'est ce qui permet à Projekt de se mettre à jour tout seul. Une archive à décompresser reste possible si vous préférez un dossier portable.

Projekt n'écrit presque rien ailleurs : ses préférences (par exemple le choix de vérifier les mises à jour) dans son dossier de configuration (`~/.config/projekt` sous Linux), et, pendant une mise à jour, un dossier temporaire à côté de son dossier, supprimé ensuite.

Tout est sur la page [Téléchargements](../../telechargements/).

## Windows

**Ce qu'il faut :** Windows 10 ou 11 en 64 bits, et un pilote de carte graphique récent (DirectX 12 ou Vulkan). Le plus simple : installer le dernier pilote du fabricant de votre carte (NVIDIA, AMD ou Intel).

### Avec l'installateur (conseillé)

1. Téléchargez `Projekt-<version>-windows-x64-setup.exe` et double-cliquez dessus.
2. Choisissez ce que vous voulez installer :
   - **Projekt** (obligatoire), dans `%LOCALAPPDATA%\Programs\Projekt` par défaut ;
   - **Raccourci sur le bureau** (un raccourci du menu Démarrer est toujours créé) ;
   - **Dossier Claude**, les fichiers qui relient Claude à Projekt ;
   - **Plugin VST3 Projekt Link**, copié dans le dossier VST3 commun de Windows. Cette case est décochée par défaut : si vous la cochez, Windows demande les droits administrateur pour cette seule étape.
3. Cliquez sur **Installer**, puis **Terminer**.

Pour désinstaller : Paramètres, Applications, Applications installées, Projekt, Désinstaller.

### Avec l'archive zip (portable)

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

3. Installez Projekt pour votre compte, sans sudo :

   ```
   sh Projekt/install.sh
   ```

   Le script copie Projekt dans `~/.local/opt/projekt`, crée la commande `~/.local/bin/projekt`, l'entrée du menu des applications et les icônes. Vous pouvez le relancer sans risque, par exemple après avoir téléchargé une nouvelle archive. Si `~/.local/bin` n'est pas dans votre `PATH`, il vous le dit : lancez alors Projekt depuis le menu des applications.
4. Pour désinstaller :

   ```
   sh ~/.local/opt/projekt/install.sh --uninstall
   ```

   Vos préférences (`~/.config/projekt`) sont conservées.

Sans installer, vous pouvez aussi lancer `./projekt.sh` depuis le dossier décompressé. Ce lanceur indique au programme où trouver les bibliothèques ffmpeg livrées dans `lib/` : lancer `./projekt` directement ne les trouve pas. Le fichier `README.txt` de l'archive résume ces commandes.

Il faut un pilote graphique qui sait faire du Vulkan ou de l'OpenGL (les pilotes standard des distributions suffisent). Pour la vidéo, ffmpeg est utilisé : s'il manque, le message d'erreur du nœud Vidéo vous le dit.

## Vérifier que tout va bien

Dans une invite de commandes sous Windows, depuis le dossier de Projekt :

```
projekt.exe --version
projekt.exe --info
```

Sous Linux, dans un terminal (après `install.sh`, la commande `projekt` suffit ; sinon `./projekt.sh` depuis le dossier décompressé) :

```
projekt --version
projekt --info
```

La première affiche le numéro de version. La seconde affiche votre carte graphique. Si elle affiche une erreur, passez à la page [Questions fréquentes et dépannage](../depannage/).

## Mises à jour automatiques

Projekt vérifie au démarrage s'il existe une version plus récente. S'il y en a une, il vous le propose : vous n'avez pas à retourner sur le site.

- **Rien ne change sans votre accord.** Le logiciel annonce la nouvelle version, et vous décidez.
- **Pour vérifier à la main**, ouvrez le menu **Aide**, puis cliquez sur **Rechercher des mises à jour…**.
- **Pour désactiver la vérification au démarrage**, ouvrez le menu **Aide** et décochez **Vérifier les mises à jour au démarrage**. C'est utile sur un poste de scène sans internet : Projekt ne cherche alors plus rien tout seul, et l'entrée **Rechercher des mises à jour…** reste disponible.

- **Ce que la mise à jour remplace.** Elle remplace les fichiers du dossier de Projekt, que vous l'ayez installé avec l'installateur, avec `install.sh` ou depuis l'archive : c'est pourquoi il doit rester inscriptible par votre compte, ce que font l'installateur et `install.sh`. Sous Windows, le plugin `Projekt Link.vst3` et le dossier `Claude` ne sont pas touchés : pour les mettre à jour, relancez le dernier installateur (ou recopiez-les depuis l'archive).

Conseil : ne mettez pas à jour juste avant un concert. Faites-le quelques jours avant, et testez vos projets.

## Et ensuite ?

Passez au [premier projet](../premier-projet/).
