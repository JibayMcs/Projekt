# Notes de la prochaine version

Texte prévu pour la prochaine section du CHANGELOG. Il n'a pas de numéro de version : il sera collé sous `## [X.Y.Z] - AAAA-MM-JJ` au moment de la release.

### Nouveautés
- **Convertisseurs automatiques** : relier une sortie Texture à une entrée Canaux (ou l'inverse), ou une sortie Géométrie à une entrée Texture, insère tout seul le nœud qui convertit (Texture vers canaux, Canaux vers texture, Rendu 3D), et se défait d'un seul Ctrl+Z. Les autres paires restent refusées, avec un message qui indique quoi faire à la place.
- **Ports surlignés** : pendant le glisser d'un fil, les ports qui peuvent le recevoir (convertisseurs compris) restent vifs, les autres s'estompent.
- **Liaison par câble** : lâcher un câble Canaux sur un réglage du panneau de paramètres le lie au canal. Si la source a plusieurs canaux, un menu **Canal à lier** demande lequel choisir.

### Améliorations
- **Infobulles des ports** : survoler un port indique son type, et les convertisseurs qu'il déclenche si on y relie un fil.
- **Messages de refus** : un fil refusé nomme les types en français (Texture, Canaux, Géométrie, Valeur) au lieu de leur nom interne, et propose la solution.
- Guide : la page Nœuds et liens décrit les conversions automatiques, les refus, les ports surlignés, les infobulles et la liaison par câble.
