"""Position à l'écran de l'en-tête d'un nœud, relevée par l'aide d'essai de Projekt.

Usage :
  python3 -I noeud.py POSITIONS NOM     affiche « X Y LARGEUR » en pixels, relatifs à la fenêtre :
                                        centre de l'en-tête et sa largeur
  python3 -I noeud.py POSITIONS         liste les noms des nœuds relevés

Codes de sortie : 0 trouvé et visible dans la zone de l'éditeur, 2 usage,
3 absent (ou fichier illisible), 4 présent mais hors de la zone visible.
"""

import json
import sys

USAGE, ABSENT, HORS_ZONE = 2, 3, 4


def charger(chemin):
    with open(chemin, encoding="utf-8") as f:
        return json.load(f)


def main(argv):
    if len(argv) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return USAGE
    try:
        etat = charger(argv[1])
    except (OSError, ValueError) as erreur:
        print(f"positions illisibles : {erreur}", file=sys.stderr)
        return ABSENT
    if len(argv) == 2:
        for n in etat.get("noeuds", []):
            print(n["nom"])
        return 0
    nom = argv[2]
    echelle = float(etat.get("echelle", 1.0))
    trouves = [n for n in etat.get("noeuds", []) if n.get("nom") == nom]
    if not trouves:
        print(f"nœud « {nom} » absent de l'éditeur", file=sys.stderr)
        return ABSENT
    r = trouves[0]["rect"]
    zone = etat["zone"]
    # Les rectangles sont en points egui ; la souris et les captures travaillent en pixels.
    centre_x = r["x"] + r["largeur"] / 2
    centre_y = r["y"] + r["hauteur"] / 2
    dans_zone = (
        zone["x"] <= centre_x <= zone["x"] + zone["largeur"]
        and zone["y"] <= centre_y <= zone["y"] + zone["hauteur"]
    )
    if not dans_zone:
        print(
            f"nœud « {nom} » hors de la zone visible de l'éditeur "
            f"(centre {centre_x:.0f},{centre_y:.0f} ; zone {zone['x']:.0f},{zone['y']:.0f} "
            f"{zone['largeur']:.0f}x{zone['hauteur']:.0f})",
            file=sys.stderr,
        )
        return HORS_ZONE
    print(f"{centre_x * echelle:.0f} {centre_y * echelle:.0f} {r['largeur'] * echelle:.0f}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
