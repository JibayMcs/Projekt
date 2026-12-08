# Notes de la prochaine version

Texte prévu pour la prochaine section du CHANGELOG. Il n'a pas de numéro de version : il sera
collé sous `## [X.Y.Z] - AAAA-MM-JJ` au moment de la release.

### Nouveautés
- **Fenêtre Cadrage** : placez la caméra d'un Rendu 3D, d'un Relief 3D, d'un Lidar ou d'une Caméra 3D en vous déplaçant dans la scène. Un guizmo en haut à droite de la vue (boule des axes, regard, déplacement, zoom, roulis) se manipule à la souris. En vol (un clic gauche capture le curseur, Échap pour sortir ; Z Q S D, Espace et Maj pour monter et descendre, A / E pour le roulis), le déplacement part lentement puis accélère, la molette règle la vitesse et Ctrl ralentit. En orbite (clic molette ou Alt + clic gauche, Maj pour le panoramique, molette pour le zoom), F recentre sur l'origine. Un geste complet s'annule d'un seul Ctrl+Z.
- **Points de vue** : enregistrez la position de la caméra sous un nom, puis revenez-y avec un fondu réglable (0 : instantané).
- **Images clés de la Caméra 3D** : posez la caméra à plusieurs moments du projet pour l'animer. Tant qu'aucune clé n'est posée, la navigation n'est qu'un aperçu.
- **Roulis de la Caméra 3D** : nouveau canal `roll` pour incliner l'horizon, modulable ou animable comme les autres réglages.
- **Scènes Ableton** : la fenêtre des slots liste les scènes (fichiers `.projekt`) avec un bouton **Parcourir…** pour chacune.
- **Projekt Link Master** : bouton **Parcourir…** pour indiquer l'exécutable de Projekt, utilisé par le bouton **Lancer Projekt**.
- **Explorateur de fichiers du système** : chaque chemin de fichier ou de dossier a un bouton **Parcourir…** (polices, dossier d'enregistrement, fichier de sous-titres, fichiers audio, fichier de sortie de l'export). **Fichier > Ouvrir**, **Enregistrer sous** et l'import d'un composant utilisent aussi l'explorateur. Sous Linux, il faut xdg-desktop-portal ou zenity ; sans l'un des deux, le chemin se saisit à la main. Un chemin dans le dossier du projet reste relatif.
- **Dépôt sur un nœud** : un fichier déposé sur un nœud qui l'accepte remplit son paramètre de fichier, au lieu de créer un nouveau nœud. Une police déposée sur un nœud Texte est prise en compte.

### Améliorations
- **Réglage fin** : maintenez Maj en faisant glisser un champ numérique pour le régler dix fois plus finement. Un nombre qui n'est pas entier affiche au moins trois décimales.
- Guide : nouvelle page **Caméra 3D et cadrage** ; les pages Interface, Nœuds et liens, Texte et formes, Sous-titres, Enregistrer et exporter, et Ableton Live avec Projekt Link décrivent le bouton **Parcourir…**, le dépôt sur un nœud et le réglage fin.
